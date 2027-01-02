//! The typed functions of the C ABI, generated from the model (#2096, docs/c-abi-generator.md,
//! section 7). Each area of the API (`base`: `ferroui-base`, `controls`: `ferroui-controls`) has a
//! crate of its own (`ferroui-capi-<area>`) that holds its generated functions, its C structs
//! (`#[repr(C)]` mirrors of the value structs) and the conversions of its enumerations, and its
//! header (`include/ferroui_<area>.h`); a library has an area only when an application selects
//! one of its functions (scripts/capi/app_library.py), so an application compiles and links only
//! what it uses (#2118).
//!
//! A generated function is a small non-generic function over the helpers of `ferroui_capi::shim`:
//! the panic boundary, the check of the UI thread, handles, text in and out, out-parameters. The
//! generator emits a function only where it has a form for every part of the signature; the rest
//! keep their status in the model with the reason.

use crate::api::{DefKind, Receiver, Signature, Workspace};
use crate::code::ident_name;
use crate::items::{ApiItem, Status};
use crate::json::Json;
use crate::shape::{ClassUse, Shape};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use syn::{Fields, Item};

/// An area of the generated ABI: the crate of the framework it covers and the crate it is
/// generated into.
pub struct AreaSpec {
    /// The name of the area (`controls`, `treedatagrid`, ...): the feature `area-<name>` of `ferroui-capi-app`.
    pub name: &'static str,
    /// The crate of the framework (`ferroui_controls`).
    pub krate: &'static str,
    /// The package of the framework crate (`ferroui-controls`).
    pub framework_package: &'static str,
    /// The package of the generated crate (`ferroui-capi-controls`).
    pub package: &'static str,
    /// Optional Cargo feature within `package` that enables this area (for multi-area crates).
    pub crate_feature: Option<&'static str>,
    /// Optional Rust submodule within `package` (`generated/<mod>.rs`, `generated/<mod>_tests.rs`).
    pub module: Option<&'static str>,
    /// Its directory.
    pub dir: &'static str,
    /// The areas whose structs, enumerations, opaques, classes and interfaces its functions use.
    pub uses: &'static [&'static str],
}

/// The areas of the generated C ABI: Wave 1 (`base`, `controls`) and Wave 2 (`#2100`, control crates).
pub const AREAS: &[AreaSpec] = &[
    AreaSpec {
        name: "base",
        krate: "ferroui_base",
        framework_package: "ferroui-base",
        package: "ferroui-capi-base",
        crate_feature: None,
        module: None,
        dir: "src/FerroUI.CApi.Base",
        uses: &[],
    },
    AreaSpec {
        name: "controls",
        krate: "ferroui_controls",
        framework_package: "ferroui-controls",
        package: "ferroui-capi-controls",
        crate_feature: None,
        module: None,
        dir: "src/FerroUI.CApi.Controls",
        uses: &["base"],
    },
    // Wave 2 (#2100): control crates, each behind its own opt-in Cargo feature in `ferroui-capi-controls-extra`.
    AreaSpec {
        name: "treedatagrid-core",
        krate: "ferroui_treedatagrid_core",
        framework_package: "ferroui-treedatagrid-core",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("treedatagrid-core"),
        module: Some("treedatagrid_core"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base"],
    },
    AreaSpec {
        name: "treedatagrid",
        krate: "ferroui_controls_treedatagrid",
        framework_package: "ferroui-controls-treedatagrid",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("treedatagrid"),
        module: Some("treedatagrid"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls", "treedatagrid-core"],
    },
    AreaSpec {
        name: "repeater",
        krate: "ferroui_controls_repeater",
        framework_package: "ferroui-controls-repeater",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("repeater"),
        module: Some("repeater"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "items-view",
        krate: "ferroui_controls_items_view",
        framework_package: "ferroui-controls-items-view",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("items-view"),
        module: Some("items_view"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls", "repeater"],
    },
    AreaSpec {
        name: "charts",
        krate: "ferroui_controls_charts",
        framework_package: "ferroui-controls-charts",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("charts"),
        module: Some("charts"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "livecharts-core",
        krate: "ferroui_livecharts",
        framework_package: "ferroui-livecharts",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("livecharts-core"),
        module: Some("livecharts_core"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base"],
    },
    AreaSpec {
        name: "livecharts",
        krate: "ferroui_controls_livecharts",
        framework_package: "ferroui-controls-livecharts",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("livecharts"),
        module: Some("livecharts"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls", "livecharts-core"],
    },
    AreaSpec {
        name: "edit-core",
        krate: "ferroui_edit_core",
        framework_package: "ferroui-edit-core",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("edit-core"),
        module: Some("edit_core"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base"],
    },
    AreaSpec {
        name: "edit",
        krate: "ferroui_edit",
        framework_package: "ferroui-edit",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("edit"),
        module: Some("edit"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls", "edit-core"],
    },
    AreaSpec {
        name: "color-picker",
        krate: "ferroui_controls_color_picker",
        framework_package: "ferroui-controls-color-picker",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("color-picker"),
        module: Some("color_picker"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "context-help",
        krate: "ferroui_controls_context_help",
        framework_package: "ferroui-controls-context-help",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("context-help"),
        module: Some("context_help"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "flip-view",
        krate: "ferroui_controls_flip_view",
        framework_package: "ferroui-controls-flip-view",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("flip-view"),
        module: Some("flip_view"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "icons",
        krate: "ferroui_controls_icons",
        framework_package: "ferroui-controls-icons",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("icons"),
        module: Some("icons"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "inking",
        krate: "ferroui_controls_inking",
        framework_package: "ferroui-controls-inking",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("inking"),
        module: Some("inking"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "keytips",
        krate: "ferroui_controls_keytips",
        framework_package: "ferroui-controls-keytips",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("keytips"),
        module: Some("keytips"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "markdown",
        krate: "ferroui_controls_markdown",
        framework_package: "ferroui-controls-markdown",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("markdown"),
        module: Some("markdown"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "motion-controls",
        krate: "ferroui_controls_motion",
        framework_package: "ferroui-controls-motion",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("motion-controls"),
        module: Some("motion_controls"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "password-box",
        krate: "ferroui_controls_password_box",
        framework_package: "ferroui-controls-password-box",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("password-box"),
        module: Some("password_box"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "pdf",
        krate: "ferroui_controls_pdf",
        framework_package: "ferroui-controls-pdf",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("pdf"),
        module: Some("pdf"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "split-menu",
        krate: "ferroui_controls_split_menu",
        framework_package: "ferroui-controls-split-menu",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("split-menu"),
        module: Some("split_menu"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "teaching-tip",
        krate: "ferroui_controls_teaching_tip",
        framework_package: "ferroui-controls-teaching-tip",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("teaching-tip"),
        module: Some("teaching_tip"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "media-controls",
        krate: "ferroui_media_controls",
        framework_package: "ferroui-media-controls",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("media-controls"),
        module: Some("media_controls"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "media-camera-controls",
        krate: "ferroui_media_camera_controls",
        framework_package: "ferroui-media-camera-controls",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("media-camera-controls"),
        module: Some("media_camera_controls"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls", "media-controls"],
    },
    AreaSpec {
        name: "media-video-controls",
        krate: "ferroui_media_video_controls",
        framework_package: "ferroui-media-video-controls",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("media-video-controls"),
        module: Some("media_video_controls"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls", "media-controls"],
    },
    AreaSpec {
        name: "webview",
        krate: "ferroui_controls_webview",
        framework_package: "ferroui-controls-webview",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("webview"),
        module: Some("webview"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls", "media-controls"],
    },
    AreaSpec {
        name: "wizard",
        krate: "ferroui_controls_wizard",
        framework_package: "ferroui-controls-wizard",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("wizard"),
        module: Some("wizard"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "render3d",
        krate: "ferroui_render3d",
        framework_package: "ferroui-render3d",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("render3d"),
        module: Some("render3d"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base"],
    },
    AreaSpec {
        name: "media3d",
        krate: "ferroui_media3d",
        framework_package: "ferroui-media3d",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("media3d"),
        module: Some("media3d"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls", "render3d"],
    },
    AreaSpec {
        name: "ribbon-core",
        krate: "ferroribbon_core",
        framework_package: "ferroribbon-core",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("ribbon-core"),
        module: Some("ribbon_core"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base"],
    },
    AreaSpec {
        name: "ribbon-platform",
        krate: "ferroribbon_platform",
        framework_package: "ferroribbon-platform",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("ribbon-platform"),
        module: Some("ribbon_platform"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base"],
    },
    AreaSpec {
        name: "ribbon",
        krate: "ferroribbon",
        framework_package: "ferroribbon",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("ribbon"),
        module: Some("ribbon"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls", "icons", "ribbon-core"],
    },
    AreaSpec {
        name: "animated-visuals",
        krate: "ferroui_animated_visuals",
        framework_package: "ferroui-animated-visuals",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("animated-visuals"),
        module: Some("animated_visuals"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "reactiveui-controls",
        krate: "ferroui_reactiveui_controls",
        framework_package: "ferroui-reactiveui-controls",
        package: "ferroui-capi-controls-extra",
        crate_feature: Some("reactiveui-controls"),
        module: Some("reactiveui_controls"),
        dir: "src/FerroUI.CApi.Controls.Extra",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "system-core",
        krate: "ferroui_system",
        framework_package: "ferroui-system",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("system-core"),
        module: Some("system_core"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
    AreaSpec {
        name: "splat",
        krate: "ferroui_splat",
        framework_package: "ferroui-splat",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("splat"),
        module: Some("splat"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "system-core"],
    },
    AreaSpec {
        name: "dependency-injection",
        krate: "ferroui_dependency_injection",
        framework_package: "ferroui-dependency-injection",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("dependency-injection"),
        module: Some("dependency_injection"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "system-core", "splat"],
    },
    AreaSpec {
        name: "reactive",
        krate: "ferroui_reactive",
        framework_package: "ferroui-reactive",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("reactive"),
        module: Some("reactive"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "system-core"],
    },
    AreaSpec {
        name: "dynamic-data",
        krate: "ferroui_dynamic_data",
        framework_package: "ferroui-dynamic-data",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("dynamic-data"),
        module: Some("dynamic_data"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "system-core", "reactive"],
    },
    AreaSpec {
        name: "reactiveui",
        krate: "ferroui_reactiveui",
        framework_package: "ferroui-reactiveui",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("reactiveui"),
        module: Some("reactiveui"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "system-core", "splat", "reactive"],
    },
    AreaSpec {
        name: "static-view-locator",
        krate: "ferroui_static_view_locator",
        framework_package: "ferroui-static-view-locator",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("static-view-locator"),
        module: Some("static_view_locator"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "splat", "reactiveui", "reactiveui-controls"],
    },
    AreaSpec {
        name: "markup-syntax",
        krate: "ferroui_markup_syntax",
        framework_package: "ferroui-markup-syntax",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("markup-syntax"),
        module: Some("markup_syntax"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "system-core"],
    },
    AreaSpec {
        name: "markup",
        krate: "ferroui_markup",
        framework_package: "ferroui-markup",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("markup"),
        module: Some("markup"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "markup-syntax"],
    },
    AreaSpec {
        name: "markup-xaml",
        krate: "ferroui_markup_xaml",
        framework_package: "ferroui-markup-xaml",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("markup-xaml"),
        module: Some("markup_xaml"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "markup"],
    },
    AreaSpec {
        name: "reload-protocol",
        krate: "ferroui_reload_protocol",
        framework_package: "ferroui-reload-protocol",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("reload-protocol"),
        module: Some("reload_protocol"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
    AreaSpec {
        name: "markup-xaml-loader",
        krate: "ferroui_markup_xaml_loader",
        framework_package: "ferroui-markup-xaml-loader",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("markup-xaml-loader"),
        module: Some("markup_xaml_loader"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "markup", "markup-xaml", "reload-protocol"],
    },
    AreaSpec {
        name: "markup-xaml-winui",
        krate: "ferroui_markup_xaml_winui",
        framework_package: "ferroui-markup-xaml-winui",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("markup-xaml-winui"),
        module: Some("markup_xaml_winui"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "markup-xaml", "markup-xaml-loader"],
    },
    AreaSpec {
        name: "xaml-interactivity",
        krate: "ferroui_xaml_interactivity",
        framework_package: "ferroui-xaml-interactivity",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("xaml-interactivity"),
        module: Some("xaml_interactivity"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "markup-xaml"],
    },
    AreaSpec {
        name: "xaml-behaviors-animations",
        krate: "ferroui_xaml_behaviors_animations",
        framework_package: "ferroui-xaml-behaviors-animations",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("xaml-behaviors-animations"),
        module: Some("xaml_behaviors_animations"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "xaml-interactions",
        krate: "ferroui_xaml_interactions",
        framework_package: "ferroui-xaml-interactions",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("xaml-interactions"),
        module: Some("xaml_interactions"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "xaml-interactivity"],
    },
    AreaSpec {
        name: "xaml-interactions-custom",
        krate: "ferroui_xaml_interactions_custom",
        framework_package: "ferroui-xaml-interactions-custom",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("xaml-interactions-custom"),
        module: Some("xaml_interactions_custom"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "system-core", "xaml-behaviors-animations", "xaml-interactivity"],
    },
    AreaSpec {
        name: "xaml-interactions-draganddrop",
        krate: "ferroui_xaml_interactions_draganddrop",
        framework_package: "ferroui-xaml-interactions-draganddrop",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("xaml-interactions-draganddrop"),
        module: Some("xaml_interactions_draganddrop"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "markup-xaml", "system-core", "xaml-interactivity"],
    },
    AreaSpec {
        name: "xaml-interactions-draggable",
        krate: "ferroui_xaml_interactions_draggable",
        framework_package: "ferroui-xaml-interactions-draggable",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("xaml-interactions-draggable"),
        module: Some("xaml_interactions_draggable"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "markup-xaml", "system-core", "xaml-interactivity"],
    },
    AreaSpec {
        name: "xaml-interactions-events",
        krate: "ferroui_xaml_interactions_events",
        framework_package: "ferroui-xaml-interactions-events",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("xaml-interactions-events"),
        module: Some("xaml_interactions_events"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "xaml-interactivity"],
    },
    AreaSpec {
        name: "xaml-interactions-reactiveui",
        krate: "ferroui_xaml_interactions_reactiveui",
        framework_package: "ferroui-xaml-interactions-reactiveui",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("xaml-interactions-reactiveui"),
        module: Some("xaml_interactions_reactiveui"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "reactive", "reactiveui", "splat", "xaml-interactivity"],
    },
    AreaSpec {
        name: "xaml-interactions-responsive",
        krate: "ferroui_xaml_interactions_responsive",
        framework_package: "ferroui-xaml-interactions-responsive",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("xaml-interactions-responsive"),
        module: Some("xaml_interactions_responsive"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "xaml-interactivity"],
    },
    AreaSpec {
        name: "xaml-behaviors",
        krate: "ferroui_xaml_behaviors",
        framework_package: "ferroui-xaml-behaviors",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("xaml-behaviors"),
        module: Some("xaml_behaviors"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "xaml-interactivity", "xaml-behaviors-animations", "xaml-interactions", "xaml-interactions-custom", "xaml-interactions-draganddrop", "xaml-interactions-draggable", "xaml-interactions-events", "xaml-interactions-reactiveui", "xaml-interactions-responsive"],
    },
    AreaSpec {
        name: "view-syntax",
        krate: "ferroui_view_syntax",
        framework_package: "ferroui-view-syntax",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("view-syntax"),
        module: Some("view_syntax"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
    AreaSpec {
        name: "view",
        krate: "ferroui_view",
        framework_package: "ferroui-view",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("view"),
        module: Some("view"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "markup"],
    },
    AreaSpec {
        name: "dialogs",
        krate: "ferroui_dialogs",
        framework_package: "ferroui-dialogs",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("dialogs"),
        module: Some("dialogs"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "markup-xaml", "system-core"],
    },
    AreaSpec {
        name: "themes-simple",
        krate: "ferroui_themes_simple",
        framework_package: "ferroui-themes-simple",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("themes-simple"),
        module: Some("themes_simple"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "dialogs", "markup-xaml"],
    },
    AreaSpec {
        name: "themes-fluent",
        krate: "ferroui_themes_fluent",
        framework_package: "ferroui-themes-fluent",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("themes-fluent"),
        module: Some("themes_fluent"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "dialogs", "markup-xaml"],
    },
    AreaSpec {
        name: "themes-winui",
        krate: "ferroui_themes_winui",
        framework_package: "ferroui-themes-winui",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("themes-winui"),
        module: Some("themes_winui"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "dialogs", "markup-xaml", "media-camera-controls", "media-video-controls"],
    },
    AreaSpec {
        name: "themes-material",
        krate: "ferroui_themes_material",
        framework_package: "ferroui-themes-material",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("themes-material"),
        module: Some("themes_material"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "dialogs", "markup-xaml", "media-camera-controls", "media-video-controls"],
    },
    AreaSpec {
        name: "themes-macos",
        krate: "ferroui_themes_macos",
        framework_package: "ferroui-themes-macos",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("themes-macos"),
        module: Some("themes_macos"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "dialogs", "markup-xaml", "media-camera-controls", "media-video-controls"],
    },
    AreaSpec {
        name: "motion",
        krate: "ferroui_motion",
        framework_package: "ferroui-motion",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("motion"),
        module: Some("motion"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
    AreaSpec {
        name: "inspect",
        krate: "ferroui_inspect",
        framework_package: "ferroui-inspect",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("inspect"),
        module: Some("inspect"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "markup", "markup-xaml"],
    },
    AreaSpec {
        name: "diagnostics",
        krate: "ferroui_diagnostics",
        framework_package: "ferroui-diagnostics",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("diagnostics"),
        module: Some("diagnostics"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "markup", "markup-xaml", "themes-winui", "color-picker", "treedatagrid-core", "treedatagrid"],
    },
    AreaSpec {
        name: "devtools",
        krate: "ferroui_devtools",
        framework_package: "ferroui-devtools",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("devtools"),
        module: Some("devtools"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "inspect"],
    },
    AreaSpec {
        name: "svg",
        krate: "ferroui_svg",
        framework_package: "ferroui-svg",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("svg"),
        module: Some("svg"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "markup-xaml"],
    },
    AreaSpec {
        name: "fonts-inter",
        krate: "ferroui_fonts_inter",
        framework_package: "ferroui-fonts-inter",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("fonts-inter"),
        module: Some("fonts_inter"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "fonts-web-core",
        krate: "ferroui_fonts_web_core",
        framework_package: "ferroui-fonts-web-core",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("fonts-web-core"),
        module: Some("fonts_web_core"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
    AreaSpec {
        name: "fonts-web",
        krate: "ferroui_fonts_web",
        framework_package: "ferroui-fonts-web",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("fonts-web"),
        module: Some("fonts_web"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "fonts-web-core"],
    },
    AreaSpec {
        name: "hot-patch",
        krate: "ferroui_hot_patch",
        framework_package: "ferroui-hot-patch",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("hot-patch"),
        module: Some("hot_patch"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "system-core"],
    },
    AreaSpec {
        name: "hot-reload",
        krate: "ferroui_hot_reload",
        framework_package: "ferroui-hot-reload",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("hot-reload"),
        module: Some("hot_reload"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "markup-xaml", "markup-xaml-loader", "reload-protocol"],
    },
    AreaSpec {
        name: "textmate-grammars",
        krate: "ferroui_textmate_grammars",
        framework_package: "ferroui-textmate-grammars",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("textmate-grammars"),
        module: Some("textmate_grammars"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
    AreaSpec {
        name: "textmate",
        krate: "ferroui_textmate",
        framework_package: "ferroui-textmate",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("textmate"),
        module: Some("textmate"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "system-core", "textmate-grammars"],
    },
    AreaSpec {
        name: "pretext",
        krate: "ferroui_pretext",
        framework_package: "ferroui-pretext",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("pretext"),
        module: Some("pretext"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
    AreaSpec {
        name: "protranslate-core",
        krate: "ferroui_protranslate_core",
        framework_package: "ferroui-protranslate-core",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("protranslate-core"),
        module: Some("protranslate_core"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
    AreaSpec {
        name: "protranslate-formats",
        krate: "ferroui_protranslate_formats",
        framework_package: "ferroui-protranslate-formats",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("protranslate-formats"),
        module: Some("protranslate_formats"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
    AreaSpec {
        name: "protranslate",
        krate: "ferroui_protranslate",
        framework_package: "ferroui-protranslate",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("protranslate"),
        module: Some("protranslate"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "controls", "dependency-injection", "markup-xaml", "protranslate-core"],
    },
    AreaSpec {
        name: "protranslate-studio",
        krate: "ferroui_protranslate_studio",
        framework_package: "ferroui-protranslate-studio",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("protranslate-studio"),
        module: Some("protranslate_studio"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "system-core", "protranslate-core", "protranslate-formats"],
    },
    AreaSpec {
        name: "mcp",
        krate: "ferroui_mcp",
        framework_package: "ferroui-mcp",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("mcp"),
        module: Some("mcp"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base", "inspect", "reload-protocol"],
    },
    // Wave 4 (#2102): platform services, media, pretext, headless, designer, ferroboard, and target-gated backends.
    AreaSpec {
        name: "ferroboard-core",
        krate: "ferroboard_core",
        framework_package: "ferroboard-core",
        package: "ferroui-capi-platform",
        crate_feature: Some("ferroboard-core"),
        module: Some("ferroboard_core"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "system-core"],
    },
    AreaSpec {
        name: "ferroboard-core-ferro",
        krate: "ferroboard_core_ferro",
        framework_package: "ferroboard-core-ferro",
        package: "ferroui-capi-platform",
        crate_feature: Some("ferroboard-core-ferro"),
        module: Some("ferroboard_core_ferro"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "ferroboard-core", "system-core"],
    },
    AreaSpec {
        name: "harfbuzz",
        krate: "ferroui_harfbuzz",
        framework_package: "ferroui-harfbuzz",
        package: "ferroui-capi-platform",
        crate_feature: Some("harfbuzz"),
        module: Some("harfbuzz"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls"],
    },
    AreaSpec {
        name: "opengl",
        krate: "ferroui_opengl",
        framework_package: "ferroui-opengl",
        package: "ferroui-capi-platform",
        crate_feature: Some("opengl"),
        module: Some("opengl"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "render3d"],
    },
    AreaSpec {
        name: "metal",
        krate: "ferroui_metal",
        framework_package: "ferroui-metal",
        package: "ferroui-capi-platform",
        crate_feature: Some("metal"),
        module: Some("metal"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "render3d"],
    },
    AreaSpec {
        name: "vulkan",
        krate: "ferroui_vulkan",
        framework_package: "ferroui-vulkan",
        package: "ferroui-capi-platform",
        crate_feature: Some("vulkan"),
        module: Some("vulkan"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "render3d"],
    },
    AreaSpec {
        name: "skia",
        krate: "ferroui_skia",
        framework_package: "ferroui-skia",
        package: "ferroui-capi-platform",
        crate_feature: Some("skia"),
        module: Some("skia"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "opengl", "render3d", "vulkan"],
    },
    AreaSpec {
        name: "android",
        krate: "ferroui_android",
        framework_package: "ferroui-android",
        package: "ferroui-capi-platform",
        crate_feature: Some("android"),
        module: Some("android"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "harfbuzz", "mcp", "opengl", "skia", "system-core", "themes-simple", "view", "vulkan"],
    },
    AreaSpec {
        name: "ferroboard-controls",
        krate: "ferroboard_controls",
        framework_package: "ferroboard-controls",
        package: "ferroui-capi-platform",
        crate_feature: Some("ferroboard-controls"),
        module: Some("ferroboard_controls"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "ferroboard-core", "ferroboard-core-ferro", "controls", "system-core"],
    },
    AreaSpec {
        name: "vello",
        krate: "ferroui_vello",
        framework_package: "ferroui-vello",
        package: "ferroui-capi-platform",
        crate_feature: Some("vello"),
        module: Some("vello"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "opengl", "render3d"],
    },
    AreaSpec {
        name: "browser",
        krate: "ferroui_browser",
        framework_package: "ferroui-browser",
        package: "ferroui-capi-platform",
        crate_feature: Some("browser"),
        module: Some("browser"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "harfbuzz", "inspect", "opengl", "skia", "themes-simple", "vello", "view"],
    },
    AreaSpec {
        name: "designer-core",
        krate: "ferroui_designer_core",
        framework_package: "ferroui-designer-core",
        package: "ferroui-capi-platform",
        crate_feature: Some("designer-core"),
        module: Some("designer_core"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base"],
    },
    AreaSpec {
        name: "designer-tools",
        krate: "ferroui_designer_tools",
        framework_package: "ferroui-designer-tools",
        package: "ferroui-capi-platform",
        crate_feature: Some("designer-tools"),
        module: Some("designer_tools"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "designer-core"],
    },
    AreaSpec {
        name: "designer-animation",
        krate: "ferroui_designer_animation",
        framework_package: "ferroui-designer-animation",
        package: "ferroui-capi-platform",
        crate_feature: Some("designer-animation"),
        module: Some("designer_animation"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "designer-core", "designer-tools", "markup", "markup-xaml"],
    },
    AreaSpec {
        name: "designer-collaboration",
        krate: "ferroui_designer_collaboration",
        framework_package: "ferroui-designer-collaboration",
        package: "ferroui-capi-platform",
        crate_feature: Some("designer-collaboration"),
        module: Some("designer_collaboration"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "designer-core"],
    },
    AreaSpec {
        name: "designer-collaboration-host",
        krate: "ferroui_designer_collaboration_host",
        framework_package: "ferroui-designer-collaboration-host",
        package: "ferroui-capi-platform",
        crate_feature: Some("designer-collaboration-host"),
        module: Some("designer_collaboration_host"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "designer-collaboration", "designer-core", "mcp"],
    },
    AreaSpec {
        name: "designer-project",
        krate: "ferroui_designer_project",
        framework_package: "ferroui-designer-project",
        package: "ferroui-capi-platform",
        crate_feature: Some("designer-project"),
        module: Some("designer_project"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "designer-core", "reload-protocol"],
    },
    AreaSpec {
        name: "designer-language",
        krate: "ferroui_designer_language",
        framework_package: "ferroui-designer-language",
        package: "ferroui-capi-platform",
        crate_feature: Some("designer-language"),
        module: Some("designer_language"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "designer-core", "designer-project", "designer-tools", "markup-syntax"],
    },
    AreaSpec {
        name: "designer-rsx",
        krate: "ferroui_designer_rsx",
        framework_package: "ferroui-designer-rsx",
        package: "ferroui-capi-platform",
        crate_feature: Some("designer-rsx"),
        module: Some("designer_rsx"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "designer-animation", "designer-core", "designer-language", "designer-project", "designer-tools", "markup", "view-syntax"],
    },
    AreaSpec {
        name: "motion-editor",
        krate: "ferroui_motion_editor",
        framework_package: "ferroui-motion-editor",
        package: "ferroui-capi-platform",
        crate_feature: Some("motion-editor"),
        module: Some("motion_editor"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "harfbuzz", "motion", "themes-winui", "vello"],
    },
    AreaSpec {
        name: "designer",
        krate: "ferroui_designer",
        framework_package: "ferroui-designer",
        package: "ferroui-capi-platform",
        crate_feature: Some("designer"),
        module: Some("designer"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "color-picker", "treedatagrid", "designer-animation", "designer-collaboration", "designer-collaboration-host", "designer-core", "designer-language", "designer-project", "designer-rsx", "designer-tools", "harfbuzz", "hot-reload", "inspect", "markup", "markup-xaml", "markup-xaml-loader", "mcp", "motion", "motion-editor", "themes-winui", "treedatagrid-core", "vello", "xaml-interactions", "xaml-interactions-custom", "xaml-interactions-responsive", "xaml-interactivity"],
    },
    AreaSpec {
        name: "remote-protocol",
        krate: "ferroui_remote_protocol",
        framework_package: "ferroui-remote-protocol",
        package: "ferroui-capi-platform",
        crate_feature: Some("remote-protocol"),
        module: Some("remote_protocol"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "system-core"],
    },
    AreaSpec {
        name: "win32",
        krate: "ferroui_win32",
        framework_package: "ferroui-win32",
        package: "ferroui-capi-platform",
        crate_feature: Some("win32"),
        module: Some("win32"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "opengl", "skia", "vulkan"],
    },
    AreaSpec {
        name: "designer-support",
        krate: "ferroui_designer_support",
        framework_package: "ferroui-designer-support",
        package: "ferroui-capi-platform",
        crate_feature: Some("designer-support"),
        module: Some("designer_support"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "designer-animation", "designer-core", "inspect", "markup-xaml", "remote-protocol"],
    },
    AreaSpec {
        name: "media",
        krate: "ferroui_media",
        framework_package: "ferroui-media",
        package: "ferroui-capi-platform",
        crate_feature: Some("media"),
        module: Some("media"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base"],
    },
    AreaSpec {
        name: "direct2d",
        krate: "ferroui_direct2d",
        framework_package: "ferroui-direct2d",
        package: "ferroui-capi-platform",
        crate_feature: Some("direct2d"),
        module: Some("direct2d"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "media", "media-controls"],
    },
    AreaSpec {
        name: "freedesktop",
        krate: "ferroui_freedesktop",
        framework_package: "ferroui-freedesktop",
        package: "ferroui-capi-platform",
        crate_feature: Some("freedesktop"),
        module: Some("freedesktop"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "system-core"],
    },
    AreaSpec {
        name: "native",
        krate: "ferroui_native",
        framework_package: "ferroui-native",
        package: "ferroui-capi-platform",
        crate_feature: Some("native"),
        module: Some("native"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "metal", "opengl"],
    },
    AreaSpec {
        name: "media-opengl",
        krate: "ferroui_media_opengl",
        framework_package: "ferroui-media-opengl",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-opengl"),
        module: Some("media_opengl"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-controls", "opengl"],
    },
    AreaSpec {
        name: "media-apple",
        krate: "ferroui_media_apple",
        framework_package: "ferroui-media-apple",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-apple"),
        module: Some("media_apple"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-controls", "media-opengl", "opengl"],
    },
    AreaSpec {
        name: "quartz",
        krate: "ferroui_quartz",
        framework_package: "ferroui-quartz",
        package: "ferroui-capi-platform",
        crate_feature: Some("quartz"),
        module: Some("quartz"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "media-apple", "metal"],
    },
    AreaSpec {
        name: "x11",
        krate: "ferroui_x11",
        framework_package: "ferroui-x11",
        package: "ferroui-capi-platform",
        crate_feature: Some("x11"),
        module: Some("x11"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "dialogs", "freedesktop", "harfbuzz", "opengl", "skia", "system-core", "themes-simple", "vulkan"],
    },
    AreaSpec {
        name: "desktop",
        krate: "ferroui_desktop",
        framework_package: "ferroui-desktop",
        package: "ferroui-capi-platform",
        crate_feature: Some("desktop"),
        module: Some("desktop"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "harfbuzz", "skia", "vello"],
    },
    AreaSpec {
        name: "headless",
        krate: "ferroui_headless",
        framework_package: "ferroui-headless",
        package: "ferroui-capi-platform",
        crate_feature: Some("headless"),
        module: Some("headless"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "harfbuzz", "system-core"],
    },
    AreaSpec {
        name: "headless-vnc",
        krate: "ferroui_headless_vnc",
        framework_package: "ferroui-headless-vnc",
        package: "ferroui-capi-platform",
        crate_feature: Some("headless-vnc"),
        module: Some("headless_vnc"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "headless"],
    },
    AreaSpec {
        name: "ios",
        krate: "ferroui_ios",
        framework_package: "ferroui-ios",
        package: "ferroui-capi-platform",
        crate_feature: Some("ios"),
        module: Some("ios"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "harfbuzz", "mcp", "metal", "opengl", "quartz", "skia", "system-core", "themes-simple", "view"],
    },
    AreaSpec {
        name: "linuxframebuffer",
        krate: "ferroui_linuxframebuffer",
        framework_package: "ferroui-linuxframebuffer",
        package: "ferroui-capi-platform",
        crate_feature: Some("linuxframebuffer"),
        module: Some("linuxframebuffer"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "harfbuzz", "opengl", "skia", "themes-simple"],
    },
    AreaSpec {
        name: "media-android",
        krate: "ferroui_media_android",
        framework_package: "ferroui-media-android",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-android"),
        module: Some("media_android"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "android", "media", "media-opengl", "opengl"],
    },
    AreaSpec {
        name: "media-qr",
        krate: "ferroui_media_qr",
        framework_package: "ferroui-media-qr",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-qr"),
        module: Some("media_qr"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media"],
    },
    AreaSpec {
        name: "media-browser",
        krate: "ferroui_media_browser",
        framework_package: "ferroui-media-browser",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-browser"),
        module: Some("media_browser"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "browser", "media", "media-controls", "media-qr", "opengl"],
    },
    AreaSpec {
        name: "media-camera",
        krate: "ferroui_media_camera",
        framework_package: "ferroui-media-camera",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-camera"),
        module: Some("media_camera"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media"],
    },
    AreaSpec {
        name: "media-camera-android",
        krate: "ferroui_media_camera_android",
        framework_package: "ferroui-media-camera-android",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-camera-android"),
        module: Some("media_camera_android"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "android", "media", "media-android", "media-camera"],
    },
    AreaSpec {
        name: "media-camera-apple",
        krate: "ferroui_media_camera_apple",
        framework_package: "ferroui-media-camera-apple",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-camera-apple"),
        module: Some("media_camera_apple"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-apple", "media-camera"],
    },
    AreaSpec {
        name: "media-camera-browser",
        krate: "ferroui_media_camera_browser",
        framework_package: "ferroui-media-camera-browser",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-camera-browser"),
        module: Some("media_camera_browser"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "browser", "media", "media-browser", "media-camera"],
    },
    AreaSpec {
        name: "media-linux",
        krate: "ferroui_media_linux",
        framework_package: "ferroui-media-linux",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-linux"),
        module: Some("media_linux"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-controls", "media-opengl", "opengl"],
    },
    AreaSpec {
        name: "media-camera-linux",
        krate: "ferroui_media_camera_linux",
        framework_package: "ferroui-media-camera-linux",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-camera-linux"),
        module: Some("media_camera_linux"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-camera", "media-linux", "media-opengl"],
    },
    AreaSpec {
        name: "media-windows",
        krate: "ferroui_media_windows",
        framework_package: "ferroui-media-windows",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-windows"),
        module: Some("media_windows"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "direct2d", "media", "media-controls", "media-opengl", "opengl", "win32"],
    },
    AreaSpec {
        name: "media-camera-windows",
        krate: "ferroui_media_camera_windows",
        framework_package: "ferroui-media-camera-windows",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-camera-windows"),
        module: Some("media_camera_windows"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-camera", "media-opengl", "media-windows"],
    },
    AreaSpec {
        name: "media-metal",
        krate: "ferroui_media_metal",
        framework_package: "ferroui-media-metal",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-metal"),
        module: Some("media_metal"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-apple", "metal"],
    },
    AreaSpec {
        name: "media-qr-android",
        krate: "ferroui_media_qr_android",
        framework_package: "ferroui-media-qr-android",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-qr-android"),
        module: Some("media_qr_android"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "android", "media", "media-camera", "media-camera-android", "media-qr"],
    },
    AreaSpec {
        name: "media-qr-apple",
        krate: "ferroui_media_qr_apple",
        framework_package: "ferroui-media-qr-apple",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-qr-apple"),
        module: Some("media_qr_apple"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-apple", "media-qr"],
    },
    AreaSpec {
        name: "media-video",
        krate: "ferroui_media_video",
        framework_package: "ferroui-media-video",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-video"),
        module: Some("media_video"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media"],
    },
    AreaSpec {
        name: "media-video-android",
        krate: "ferroui_media_video_android",
        framework_package: "ferroui-media-video-android",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-video-android"),
        module: Some("media_video_android"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "android", "media", "media-android", "media-video"],
    },
    AreaSpec {
        name: "media-video-apple",
        krate: "ferroui_media_video_apple",
        framework_package: "ferroui-media-video-apple",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-video-apple"),
        module: Some("media_video_apple"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-apple", "media-video"],
    },
    AreaSpec {
        name: "media-video-browser",
        krate: "ferroui_media_video_browser",
        framework_package: "ferroui-media-video-browser",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-video-browser"),
        module: Some("media_video_browser"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "browser", "media-browser", "media-video"],
    },
    AreaSpec {
        name: "media-video-linux",
        krate: "ferroui_media_video_linux",
        framework_package: "ferroui-media-video-linux",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-video-linux"),
        module: Some("media_video_linux"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-linux", "media-opengl", "media-video"],
    },
    AreaSpec {
        name: "media-video-windows",
        krate: "ferroui_media_video_windows",
        framework_package: "ferroui-media-video-windows",
        package: "ferroui-capi-platform",
        crate_feature: Some("media-video-windows"),
        module: Some("media_video_windows"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "media", "media-opengl", "media-video", "media-windows"],
    },
    AreaSpec {
        name: "pretext-contracts",
        krate: "ferroui_pretext_contracts",
        framework_package: "ferroui-pretext-contracts",
        package: "ferroui-capi-platform",
        crate_feature: Some("pretext-contracts"),
        module: Some("pretext_contracts"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base"],
    },
    AreaSpec {
        name: "pretext-layout",
        krate: "ferroui_pretext_layout",
        framework_package: "ferroui-pretext-layout",
        package: "ferroui-capi-platform",
        crate_feature: Some("pretext-layout"),
        module: Some("pretext_layout"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "pretext"],
    },
    AreaSpec {
        name: "pretext-media",
        krate: "ferroui_pretext_media",
        framework_package: "ferroui-pretext-media",
        package: "ferroui-capi-platform",
        crate_feature: Some("pretext-media"),
        module: Some("pretext_media"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "pretext"],
    },
    AreaSpec {
        name: "reactive-testing",
        krate: "ferroui_reactive_testing",
        framework_package: "ferroui-reactive-testing",
        package: "ferroui-capi-platform",
        crate_feature: Some("reactive-testing"),
        module: Some("reactive_testing"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "reactive"],
    },
    AreaSpec {
        name: "reactiveui-testing",
        krate: "ferroui_reactiveui_testing",
        framework_package: "ferroui-reactiveui-testing",
        package: "ferroui-capi-platform",
        crate_feature: Some("reactiveui-testing"),
        module: Some("reactiveui_testing"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "reactive", "reactive-testing", "reactiveui", "splat", "system-core"],
    },
    AreaSpec {
        name: "wayland",
        krate: "ferroui_wayland",
        framework_package: "ferroui-wayland",
        package: "ferroui-capi-platform",
        crate_feature: Some("wayland"),
        module: Some("wayland"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "dialogs", "freedesktop", "harfbuzz", "opengl", "skia", "themes-simple", "x11"],
    },
    AreaSpec {
        name: "winui",
        krate: "ferroui_winui",
        framework_package: "ferroui-winui",
        package: "ferroui-capi-platform",
        crate_feature: Some("winui"),
        module: Some("winui"),
        dir: "src/FerroUI.CApi.Platform",
        uses: &["base", "controls", "system-core", "win32"],
    },
    AreaSpec {
        name: "physics",
        krate: "ferroui_physics",
        framework_package: "ferroui-physics",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("physics"),
        module: Some("physics"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
    AreaSpec {
        name: "nodegraph",
        krate: "ferroui_nodegraph",
        framework_package: "ferroui-nodegraph",
        package: "ferroui-capi-frameworks",
        crate_feature: Some("nodegraph"),
        module: Some("nodegraph"),
        dir: "src/FerroUI.CApi.Frameworks",
        uses: &["base"],
    },
];
/// Target preprocessor guard for a target-specific area header (`None` for cross-platform areas).
fn target_c_guard(area_name: &str) -> Option<&'static str> {
    match area_name {
        "metal" => Some("defined(__APPLE__)"),
        "android" => Some("defined(__ANDROID__)"),
        "browser" => Some("defined(__EMSCRIPTEN__) || defined(__wasm__)"),
        "win32" => Some("defined(_WIN32)"),
        "direct2d" => Some("defined(_WIN32)"),
        "freedesktop" => Some("defined(__linux__) && !defined(__ANDROID__)"),
        "native" => Some("defined(__APPLE__) && (!defined(TARGET_OS_IPHONE) || !TARGET_OS_IPHONE)"),
        "media-apple" => Some("defined(__APPLE__)"),
        "quartz" => Some("defined(__APPLE__) && (!defined(TARGET_OS_IPHONE) || !TARGET_OS_IPHONE)"),
        "x11" => Some("defined(__linux__) && !defined(__ANDROID__)"),
        "ios" => Some("defined(__APPLE__) && defined(TARGET_OS_IPHONE) && TARGET_OS_IPHONE"),
        "linuxframebuffer" => Some("defined(__linux__) && !defined(__ANDROID__)"),
        "media-android" => Some("defined(__ANDROID__)"),
        "media-browser" => Some("defined(__EMSCRIPTEN__) || defined(__wasm__)"),
        "media-camera-android" => Some("defined(__ANDROID__)"),
        "media-camera-apple" => Some("defined(__APPLE__)"),
        "media-camera-browser" => Some("defined(__EMSCRIPTEN__) || defined(__wasm__)"),
        "media-linux" => Some("defined(__linux__) && !defined(__ANDROID__)"),
        "media-camera-linux" => Some("defined(__linux__) && !defined(__ANDROID__)"),
        "media-windows" => Some("defined(_WIN32)"),
        "media-camera-windows" => Some("defined(_WIN32)"),
        "media-metal" => Some("defined(__APPLE__)"),
        "media-qr-android" => Some("defined(__ANDROID__)"),
        "media-qr-apple" => Some("defined(__APPLE__)"),
        "media-video-android" => Some("defined(__ANDROID__)"),
        "media-video-apple" => Some("defined(__APPLE__)"),
        "media-video-browser" => Some("defined(__EMSCRIPTEN__) || defined(__wasm__)"),
        "media-video-linux" => Some("defined(__linux__) && !defined(__ANDROID__)"),
        "media-video-windows" => Some("defined(_WIN32)"),
        "wayland" => Some("defined(__linux__) && !defined(__ANDROID__)"),
        "winui" => Some("defined(_WIN32)"),
        _ => None,
    }
}


fn area_spec(name: &str) -> Option<&'static AreaSpec> {
    AREAS.iter().find(|area| area.name == name)
}

fn area_c_name(name: &str) -> String {
    name.replace('-', "_")
}

fn area_of_crate(krate: &str) -> Option<&'static str> {
    AREAS.iter().find(|area| area.krate == krate).map(|area| area.name)
}

fn area_uses_transitively(from: &str, target: &str) -> bool {
    if from == target || target == "system" {
        return true;
    }
    let mut stack = vec![from];
    let mut visited = HashSet::new();
    while let Some(current) = stack.pop() {
        if !visited.insert(current) {
            continue;
        }
        if let Some(spec) = area_spec(current) {
            for &used in spec.uses {
                if used == target {
                    return true;
                }
                stack.push(used);
            }
        }
    }
    false
}

/// What the generator wrote: the files, and each generated function with its area.
#[derive(Default)]
pub struct Generated {
    pub files: Vec<(String, String)>,
    /// (area, C function, the path of the item).
    pub functions: Vec<(String, String, String)>,
    /// (area, C struct, the path of the struct).
    pub structs: Vec<(String, String, String)>,
    /// (area, the path of the enumeration).
    pub enums: Vec<(String, String)>,
    /// The structs that cross by value although they are no C structs of the first functions, by their paths,
    /// with how one with private fields is made and read.
    pub by_value: BTreeMap<String, Option<Access>>,
}

/// A C type and its Rust form at the boundary.
#[derive(Clone, Debug)]
struct CType {
    rust: String,
    c: String,
}

fn ctype(rust: &str, c: &str) -> CType {
    CType {
        rust: rust.to_string(),
        c: c.to_string(),
    }
}

/// A parameter of a generated function.
#[derive(Clone, Debug)]
struct CParam {
    name: String,
    ty: CType,
    /// What a test passes for it.
    zero: String,
}

fn words(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = name.chars().collect();
    for (index, &ch) in chars.iter().enumerate() {
        if ch == '_' || ch == '.' || ch == '-' {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            continue;
        }
        let boundary = ch.is_uppercase()
            && index > 0
            && (chars[index - 1].is_lowercase()
                || chars[index - 1].is_ascii_digit()
                || (chars[index - 1].is_uppercase()
                    && chars.get(index + 1).is_some_and(|next| next.is_lowercase())));
        if boundary && !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
        current.extend(ch.to_lowercase());
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

pub(crate) fn snake(name: &str) -> String {
    words(name).join("_")
}

fn pascal(name: &str) -> String {
    words(name)
        .iter()
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect()
}

/// The words a C name may not use, and those Rust reserves.
const RESERVED: &[&str] = &[
    "auto",
    "break",
    "case",
    "char",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extern",
    "float",
    "for",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "register",
    "restrict",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "struct",
    "switch",
    "typedef",
    "union",
    "unsigned",
    "void",
    "volatile",
    "while",
    "bool",
    "true",
    "false",
    "as",
    "async",
    "await",
    "crate",
    "dyn",
    "fn",
    "impl",
    "in",
    "let",
    "loop",
    "match",
    "mod",
    "move",
    "mut",
    "pub",
    "ref",
    "self",
    "Self",
    "super",
    "trait",
    "type",
    "unsafe",
    "use",
    "where",
    "abstract",
    "become",
    "box",
    "final",
    "macro",
    "override",
    "priv",
    "typeof",
    "unsized",
    "virtual",
    "yield",
    "try",
    "gen",
    "object",
    "out",
    "buffer",
    "capacity",
    "length",
    "present",
    "result",
    "this",
    "shim",
    "receiver",
    "target",
    "error",
    "value_length",
];

fn safe_name(name: &str, used: &mut HashSet<String>) -> String {
    let mut name = snake(name.trim_start_matches('_'));
    if name.is_empty() {
        name = "value".to_string();
    }
    if RESERVED.contains(&name.as_str()) || name.starts_with(|ch: char| ch.is_ascii_digit()) {
        name.push('_');
    }
    while !used.insert(name.clone()) {
        name.push('_');
    }
    name
}

/// The name of an out-parameter (`out`, `buffer`, `present`, ...): the names a parameter of the
/// framework may not take, so they are free unless a second out-parameter took them.
fn out_name(name: &str, used: &mut HashSet<String>) -> String {
    let mut name = name.to_string();
    while !used.insert(name.clone()) {
        name.push('_');
    }
    name
}

/// A primitive whose Rust and C forms are the same bytes in a sequence (not `usize`, `isize` or
/// `char`, which cross converted).
fn plain_prim(kind: &str) -> bool {
    !matches!(kind, "usize" | "isize" | "char") && prim(kind).is_some()
}

/// The C form of a primitive.
fn prim(name: &str) -> Option<CType> {
    Some(match name {
        "bool" => ctype("bool", "bool"),
        "i8" => ctype("i8", "int8_t"),
        "i16" => ctype("i16", "int16_t"),
        "i32" => ctype("i32", "int32_t"),
        "i64" | "isize" | "usize" => ctype("i64", "int64_t"),
        "u8" => ctype("u8", "uint8_t"),
        "u16" => ctype("u16", "uint16_t"),
        "u32" | "char" => ctype("u32", "uint32_t"),
        "u64" => ctype("u64", "uint64_t"),
        "f32" => ctype("f32", "float"),
        "f64" => ctype("f64", "double"),
        _ => return None,
    })
}

fn zero_of(ty: &CType) -> String {
    match ty.rust.as_str() {
        text if text.starts_with("Option<")
            || text.ends_with("FerroReleaseFn")
            || text.ends_with("FerroEventDataFn") =>
        {
            "None".to_string()
        }
        "bool" => "false".to_string(),
        "f32" | "f64" => "0.0".to_string(),
        text if text.starts_with("*const") => "std::ptr::null()".to_string(),
        text if text.starts_with("*mut") => "std::ptr::null_mut()".to_string(),
        text if text != "FerroHandle"
            && (text.starts_with("Ferro") || text.contains("::Ferro")) =>
        {
            "zeroed()".to_string()
        }
        _ => "0".to_string(),
    }
}

/// The value structs, unit enumerations, opaque handle types and interfaces the areas generate.
struct Types {
    /// path -> (area, C name of the mirror)
    structs: BTreeMap<String, (String, String)>,
    /// path -> (area, C name of the mirror): small structs that cross as handles, and as C structs
    /// in the `_by_value` functions ([`by_value_structs`]).
    by_value: BTreeMap<String, (String, String)>,
    /// path -> how a small struct with private fields is made and read.
    access: HashMap<String, Access>,
    /// path -> (area, snake name of the conversions, upper-case prefix of the constants)
    enums: BTreeMap<String, (String, String, String)>,
    /// path -> (owner area or "system", derives Clone): opaque structs and data enumerations (#2099).
    opaques: BTreeMap<String, (String, bool)>,
    /// Opaque types that do not change and hold plain data only ([`values_of_no_thread`]).
    any_thread: BTreeSet<String>,
    /// path -> owner area or "system": concrete object-safe public traits (#2099).
    interfaces: BTreeMap<String, String>,
}

/// How a small struct with private fields is made and read through its public functions.
#[derive(Clone)]
pub struct Access {
    /// The constructor that takes every field.
    pub make: String,
    /// The places of its parameters among the fields.
    pub order: Vec<usize>,
    /// The method that returns each field.
    pub read: Vec<String>,
}

/// The areas whose values are also given as the interface they implement: the palettes of colors a
/// view takes, and the converters a binding does. Nothing in them takes such a value apart, which a
/// shared one does not allow.
const SHARED_AREAS: [&str; 1] = ["color-picker"];

/// Which C ABI form of a function is being planned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlanForm {
    /// The primary generated function (`ferro_<type>_<member>`).
    Default,
    /// The `_view` zero-copy form for a sequence result (`FerroSlice`, #2097).
    View,
    /// The `_buffer` zero-copy form for a locked framebuffer result (`FerroHandle* lock, FerroBuffer* buffer`, #2069, #2097).
    Buffer,
    /// The `_by_value` form: small structs of numbers cross as C structs, not as handles.
    Value,
}

/// The generator of the areas.
struct Generator<'a> {
    workspace: &'a Workspace,
    /// public path -> (crate, definition)
    defs: HashMap<String, (usize, usize)>,
    types: Types,
    hand_written: &'a HashSet<String>,
    /// Which form (`Default`, `View`, or `Buffer`) is being planned.
    plan_form: std::cell::Cell<PlanForm>,
    /// The argument types of routed events, by path: their members become accessors of the event
    /// being handled.
    event_args: HashSet<String>,
    /// Short snake-case names owned by a `DefKind::Class` in core ABI v1 areas (`base`, `controls`):
    /// a non-class type in another area prefixes its functions with its area name so the class
    /// keeps the unprefixed `ferro_<class>_<member>` ABI name.
    class_short_names: HashSet<(String, &'static str)>,
}

/// One planned parameter: its C parameters, prelude statements, optional scope wrappers (for
/// borrowed opaque handles), and the Rust argument expression.
struct ParamPlan {
    params: Vec<CParam>,
    prelude: Vec<String>,
    wrappers: Vec<(String, String)>,
    argument: String,
    fails_on_zero: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SharedPtr {
    Rc,
    RefRc,
    Arc,
    RefArc,
    Box,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DynPtr {
    Rc,
    RefRc,
    Arc,
    RefArc,
    Box,
    Ref,
    RefMut,
}

fn parse_shared_ptr(ty: &str) -> Option<SharedPtr> {
    let compact: String = ty.chars().filter(|ch| !ch.is_whitespace()).collect();
    if compact.starts_with("&Rc<") || compact.starts_with("&std::rc::Rc<") {
        Some(SharedPtr::RefRc)
    } else if compact.starts_with("Rc<") || compact.starts_with("std::rc::Rc<") {
        Some(SharedPtr::Rc)
    } else if compact.starts_with("&Arc<") || compact.starts_with("&std::sync::Arc<") {
        Some(SharedPtr::RefArc)
    } else if compact.starts_with("Arc<") || compact.starts_with("std::sync::Arc<") {
        Some(SharedPtr::Arc)
    } else if compact.starts_with("Box<") {
        Some(SharedPtr::Box)
    } else {
        None
    }
}

fn parse_dyn_ptr(ty: &str) -> Option<(DynPtr, &'static str)> {
    let compact: String = ty.chars().filter(|ch| !ch.is_whitespace()).collect();
    if compact.contains('\'') || compact.contains('=') {
        return None;
    }
    match compact.as_str() {
        "BoxedValue" | "ferroui_base::BoxedValue" | "ResourceValue" | "ferroui_base::ResourceValue" => {
            return Some((DynPtr::Rc, ""));
        }
        "&BoxedValue" | "&ferroui_base::BoxedValue" => {
            return Some((DynPtr::RefRc, ""));
        }
        _ => {}
    }
    let (ptr, rest) = if let Some(rest) = compact
        .strip_prefix("&Rc<dyn")
        .or_else(|| compact.strip_prefix("&std::rc::Rc<dyn"))
    {
        (DynPtr::RefRc, rest.strip_suffix('>')?)
    } else if let Some(rest) = compact
        .strip_prefix("Rc<dyn")
        .or_else(|| compact.strip_prefix("std::rc::Rc<dyn"))
    {
        (DynPtr::Rc, rest.strip_suffix('>')?)
    } else if let Some(rest) = compact
        .strip_prefix("&Arc<dyn")
        .or_else(|| compact.strip_prefix("&std::sync::Arc<dyn"))
    {
        (DynPtr::RefArc, rest.strip_suffix('>')?)
    } else if let Some(rest) = compact
        .strip_prefix("Arc<dyn")
        .or_else(|| compact.strip_prefix("std::sync::Arc<dyn"))
    {
        (DynPtr::Arc, rest.strip_suffix('>')?)
    } else if let Some(rest) = compact.strip_prefix("Box<dyn") {
        (DynPtr::Box, rest.strip_suffix('>')?)
    } else if let Some(rest) = compact.strip_prefix("&mutdyn") {
        (DynPtr::RefMut, rest)
    } else if let Some(rest) = compact.strip_prefix("&dyn") {
        (DynPtr::Ref, rest)
    } else {
        return None;
    };
    let rest = rest.trim_matches(|ch| ch == '(' || ch == ')');
    let mut parts = rest.split('+');
    let _trait_part = parts.next()?;
    let mut send = false;
    let mut sync = false;
    for bound in parts {
        match bound {
            "Send" => send = true,
            "Sync" => sync = true,
            _ => return None,
        }
    }
    let bounds = match (send, sync) {
        (true, true) => " + Send + Sync",
        (true, false) => " + Send",
        (false, true) => " + Sync",
        (false, false) => "",
    };
    Some((ptr, bounds))
}

fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut angle = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    for ch in text.chars() {
        match ch {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            ',' if angle == 0 && paren == 0 && bracket == 0 => {
                parts.push(current.trim().to_string());
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(ch);
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}

fn tuple_inners(ty: &str) -> Option<Vec<String>> {
    let trimmed = ty.trim();
    let inner = trimmed.strip_prefix('(')?.strip_suffix(')')?;
    let parts = split_top_level(inner);
    (!parts.is_empty()).then_some(parts)
}

fn is_static_ref(ty: &str) -> bool {
    let compact: String = ty.chars().filter(|ch| !ch.is_whitespace()).collect();
    compact.starts_with("&'static") && !compact.starts_with("&'staticmut")
}

fn is_static_mut_ref(ty: &str) -> bool {
    let compact: String = ty.chars().filter(|ch| !ch.is_whitespace()).collect();
    compact.starts_with("&'staticmut")
}

/// The plan of the result: the out-parameters, their checks before the call and the writes.
struct OutPlan {
    params: Vec<CParam>,
    checks: Vec<String>,
    writes: Vec<String>,
}

type Plan<T> = Result<T, String>;

impl<'a> Generator<'a> {
    /// The path of the area module of `area`, as generated code of `from` names it.
    fn area_path(&self, area: &str, from: &str) -> String {
        let target = area_spec(area);
        let source = area_spec(from);
        match (target, source) {
            (Some(t), Some(s)) if t.package == s.package => match t.module {
                Some(m) => format!("crate::{m}"),
                None => "crate".to_string(),
            },
            (Some(t), _) => {
                let pkg = t.package.replace('-', "_");
                match t.module {
                    Some(m) => format!("::{pkg}::{m}"),
                    None => format!("::{pkg}"),
                }
            }
            (None, _) => {
                if area == from {
                    "crate".to_string()
                } else {
                    format!("::ferroui_capi_{}", area_c_name(area))
                }
            }
        }
    }

    fn opaque_path(&self, from: &str) -> String {
        format!("{}::opaque", self.area_path("base", from))
    }

    fn can_use(&self, owner: &str, from: &str) -> bool {
        area_uses_transitively(from, owner)
    }

    fn class_reachable(&self, path: &str, from: &str) -> Plan<()> {
        let krate = path.split("::").next().unwrap_or_default();
        let owner = area_of_crate(krate)
            .ok_or_else(|| format!("class {path} belongs to crate `{krate}`, not in any generated area"))?;
        if !self.can_use(owner, from) {
            return Err(format!("class {path} belongs to `{owner}`, not reachable from `{from}`"));
        }
        Ok(())
    }

    fn opaque_clone(&self, path: &str, from: &str) -> Plan<bool> {
        let (owner, is_clone) = self
            .types
            .opaques
            .get(path)
            .ok_or_else(|| format!("{path} has no C struct or opaque handle yet"))?;
        if !self.can_use(owner, from) {
            return Err(format!("{path} belongs to `{owner}`, not reachable from `{from}`"));
        }
        Ok(*is_clone)
    }

    /// The interface the values of a struct are given as too, where the functions of an area take
    /// values by it ([`SHARED_AREAS`]): the only one the struct implements.
    fn shared_interface(&self, path: &str, area: &str) -> Option<&str> {
        if !SHARED_AREAS.contains(&area) {
            return None;
        }
        let &(krate, def) = self.defs.get(path)?;
        let mut known = self.workspace.crates[krate]
            .implements
            .get(&def)?
            .iter()
            .filter(|name| self.interface_reachable(name, area).is_ok());
        known.next().filter(|_| known.next().is_none()).map(String::as_str)
    }

    fn interface_reachable(&self, path: &str, from: &str) -> Plan<()> {
        let owner = self
            .types
            .interfaces
            .get(path)
            .ok_or_else(|| format!("interface {path} is not available for opaque handles"))?;
        if !self.can_use(owner, from) {
            return Err(format!("interface {path} belongs to `{owner}`, not reachable from `{from}`"));
        }
        Ok(())
    }

    /// Whether a member is of a small struct, takes one or returns one.
    fn has_small_struct(&self, item: &ApiItem) -> bool {
        fn holds(shape: &Shape, types: &Types) -> bool {
            match shape {
                Shape::Struct(path) => types.by_value.contains_key(path),
                Shape::Ref { inner, .. }
                | Shape::Option(inner)
                | Shape::Slice(inner)
                | Shape::Vec(inner)
                | Shape::Iter(inner)
                | Shape::Result(inner, _) => holds(inner, types),
                Shape::Tuple(items) => items.iter().any(|item| holds(item, types)),
                _ => false,
            }
        }
        let of_small = item.parent.as_ref().is_some_and(|parent| self.types.by_value.contains_key(parent))
            && item.signature.as_ref().is_some_and(|signature| signature.receiver != Receiver::None);
        of_small
            || item.signature.as_ref().is_some_and(|signature| {
                holds(&signature.output.shape, &self.types)
                    || signature.params.iter().any(|param| holds(&param.shape, &self.types))
            })
    }

    fn enum_conversion(&self, path: &str, from: &str) -> Plan<(String, String)> {
        let (area, name, _) = self
            .types
            .enums
            .get(path)
            .ok_or_else(|| format!("the enumeration {path} has no conversion yet"))?;
        if !self.can_use(area, from) {
            return Err(format!("the enumeration {path} belongs to `{area}`, not reachable from `{from}`"));
        }
        let module = self.area_path(area, from);
        Ok((
            format!("{module}::enums::{name}_from"),
            format!("{module}::enums::{name}_to"),
        ))
    }

    fn mirror(&self, path: &str, from: &str) -> Plan<(String, String)> {
        let small = || {
            (self.plan_form.get() == PlanForm::Value)
                .then(|| self.types.by_value.get(path))
                .flatten()
        };
        let (area, name) = self
            .types
            .structs
            .get(path)
            .or_else(small)
            .ok_or_else(|| format!("{path} has no C struct yet"))?;
        if !self.can_use(area, from) {
            return Err(format!("{path} belongs to `{area}`, not reachable from `{from}`"));
        }
        Ok((
            format!("{}::{name}", self.area_path(area, from)),
            name.clone(),
        ))
    }

    /// How a text parameter written as `ty` is made from a `&str` named `name`.
    fn text_argument(ty: &str, name: &str) -> Option<String> {
        let compact: String = ty.chars().filter(|ch| !ch.is_whitespace()).collect();
        Some(match compact.as_str() {
            "&str" | "implInto<String>" | "implAsRef<str>" => name.to_string(),
            "String" => format!("{name}.to_owned()"),
            "&String" => format!("&{name}.to_owned()"),
            "Rc<str>" | "std::rc::Rc<str>" => format!("std::rc::Rc::<str>::from({name})"),
            "Arc<str>" | "std::sync::Arc<str>" => format!("std::sync::Arc::<str>::from({name})"),
            "Box<str>" => format!("Box::<str>::from({name})"),
            text if text.starts_with("Cow<") && text.ends_with("str>") => {
                format!("std::borrow::Cow::Borrowed({name})")
            }
            text if text.len() == 1 && text.chars().all(|ch| ch.is_ascii_uppercase()) => {
                name.to_string()
            }
            _ => return None,
        })
    }

    fn param(
        &self,
        name: &str,
        ty: &str,
        shape: &Shape,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<ParamPlan> {
        let c = safe_name(name, used);
        let plain = |ty: CType| CParam {
            zero: zero_of(&ty),
            name: c.clone(),
            ty,
        };
        match shape {
            Shape::Prim(kind) => {
                let ty = prim(kind).ok_or_else(|| format!("a {kind} has no C form"))?;
                let argument = match *kind {
                    "usize" => format!("shim::index({c})?"),
                    "isize" => format!("shim::signed_index({c})?"),
                    "char" => format!("shim::character({c})?"),
                    _ => c.clone(),
                };
                Ok(ParamPlan {
                    params: vec![plain(ty)],
                    prelude: Vec::new(),
                    wrappers: Vec::new(),
                    argument,
                    fails_on_zero: false,
                })
            }
            Shape::Duration => Ok(ParamPlan {
                params: vec![plain(ctype("i64", "int64_t"))],
                prelude: Vec::new(),
                wrappers: Vec::new(),
                argument: format!("shim::duration({c})?"),
                fails_on_zero: false,
            }),
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Str) => self.text_param(&c, ty, used),
            Shape::String => self.text_param(&c, ty, used),
            characters if is_characters(ty, characters) => {
                let mut plan = self.sequence_param(&c, name, &Shape::Prim("u16"), false, false, area, used)?;
                plan.argument = format!("{}::ferroui_base::utilities::ReadOnlyMemory::from_slice({c})", if ty.trim_start().starts_with('&') { "&" } else { "" });
                Ok(plan)
            }
            // An address crosses as its text.
            url if is_url(url) => {
                let mut plan = self.text_param(&c, "&str", used)?;
                let length = plan.params[1].name.clone();
                plan.prelude = vec![format!(
                    "let {c} = shim::parsed({}unsafe {{ shim::text({c}, {length}) }}?{})?;", if foreign(url).is_some_and(crate::items::names_locale) { "shim::tag(" } else { "" }, if foreign(url).is_some_and(crate::items::names_locale) { ")" } else { "" }
                )];
                plan.argument = if ty.trim_start().starts_with('&') { format!("&{c}") } else { c.clone() };
                Ok(plan)
            }
            Shape::Enum(path) => {
                let (from, _) = self.enum_conversion(path, area)?;
                Ok(ParamPlan {
                    params: vec![plain(ctype("i32", "int32_t"))],
                    prelude: Vec::new(),
                    wrappers: Vec::new(),
                    argument: format!("{from}({c})?"),
                    fails_on_zero: false,
                })
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Enum(_)) => {
                let Shape::Enum(path) = &**inner else {
                    unreachable!()
                };
                let (from, _) = self.enum_conversion(path, area)?;
                Ok(ParamPlan {
                    params: vec![plain(ctype("i32", "int32_t"))],
                    prelude: vec![format!("let {c} = {from}({c})?;")],
                    wrappers: Vec::new(),
                    argument: format!("&{c}"),
                    fails_on_zero: false,
                })
            }
            Shape::Class {
                path,
                by: ClassUse::Ref,
            } => {
                self.class_reachable(path, area)?;
                Ok(ParamPlan {
                    params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                    prelude: vec![format!("let {c} = shim::object::<::{path}>({c})?;")],
                    wrappers: Vec::new(),
                    argument: c.clone(),
                    fails_on_zero: true,
                })
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Class { .. }) => {
                let Shape::Class { path, by } = &**inner else {
                    unreachable!()
                };
                if *by == ClassUse::Weak {
                    return Err("a weak reference".to_string());
                }
                self.class_reachable(path, area)?;
                Ok(ParamPlan {
                    params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                    prelude: vec![format!("let {c} = shim::object::<::{path}>({c})?;")],
                    wrappers: Vec::new(),
                    argument: format!("&{c}"),
                    fails_on_zero: true,
                })
            }
            Shape::Struct(path) => {
                if let Ok((mirror, c_name)) = self.mirror(path, area) {
                    Ok(ParamPlan {
                        params: vec![plain(CType {
                            rust: mirror,
                            c: c_name,
                        })],
                        prelude: Vec::new(),
                        wrappers: Vec::new(),
                        argument: format!("{c}.into_rust()?"),
                        fails_on_zero: false,
                    })
                } else {
                    let is_clone = self.opaque_clone(path, area)?;
                    let opaque = self.opaque_path(area);
                    let fetch = if is_clone { "clone_value" } else { "take" };
                    Ok(ParamPlan {
                        params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                        prelude: vec![format!("let {c} = {opaque}::{fetch}::<::{path}>({c})?;")],
                        wrappers: Vec::new(),
                        argument: c.clone(),
                        fails_on_zero: true,
                    })
                }
            }
            Shape::DataEnum(path) => {
                let is_clone = self.opaque_clone(path, area)?;
                let opaque = self.opaque_path(area);
                let fetch = if is_clone { "clone_value" } else { "take" };
                Ok(ParamPlan {
                    params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                    prelude: vec![format!("let {c} = {opaque}::{fetch}::<::{path}>({c})?;")],
                    wrappers: Vec::new(),
                    argument: c.clone(),
                    fails_on_zero: true,
                })
            }
            Shape::Ref { inner, mutable }
                if matches!(**inner, Shape::Struct(_) | Shape::DataEnum(_)) =>
            {
                let path = match &**inner {
                    Shape::Struct(path) | Shape::DataEnum(path) => path,
                    _ => unreachable!(),
                };
                if *mutable && is_static_mut_ref(ty) {
                    return Err(format!("`&'static mut {path}` is not in this wave"));
                }
                if !*mutable && is_static_ref(ty) {
                    let _ = self.opaque_clone(path, area)?;
                    let opaque = self.opaque_path(area);
                    return Ok(ParamPlan {
                        params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                        prelude: vec![format!("let {c} = {opaque}::get_static::<::{path}>({c})?;")],
                        wrappers: Vec::new(),
                        argument: c.clone(),
                        fails_on_zero: true,
                    });
                }
                if *mutable && self.plan_form.get() == PlanForm::Value {
                    if let Ok((mirror, c_name)) = self.mirror(path, area) {
                        let place = safe_name(&format!("{c}_place"), used);
                        return Ok(ParamPlan {
                            params: vec![CParam {
                                name: c.clone(),
                                ty: CType { rust: format!("*mut {mirror}"), c: format!("{c_name}*") },
                                zero: "std::ptr::null_mut()".to_string(),
                            }],
                            prelude: vec![
                                format!("let {place} = unsafe {{ shim::out({c}) }}?;"),
                                format!("let mut {c} = unsafe {{ shim::value({c}.cast_const()) }}?.into_rust()?;"),
                            ],
                            wrappers: vec![(
                                "(|| -> shim::Outcome<()> {".to_string(),
                                format!("}})()?;\n        {place}.set({mirror}::from_rust(&{c}));"),
                            )],
                            argument: format!("&mut {c}"),
                            fails_on_zero: true,
                        });
                    }
                }
                if !*mutable && matches!(**inner, Shape::Struct(_)) {
                    if let Ok((mirror, c_name)) = self.mirror(path, area) {
                        return Ok(ParamPlan {
                            params: vec![plain(CType {
                                rust: format!("*const {mirror}"),
                                c: format!("const {c_name}*"),
                            })],
                            prelude: vec![format!(
                                "let {c} = unsafe {{ shim::value({c}) }}?.into_rust()?;"
                            )],
                            wrappers: Vec::new(),
                            argument: format!("&{c}"),
                            fails_on_zero: true,
                        });
                    }
                }
                let _ = self.opaque_clone(path, area)?;
                let opaque = self.opaque_path(area);
                let with_fn = if *mutable { "with_mut" } else { "with" };
                Ok(ParamPlan {
                    params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                    prelude: Vec::new(),
                    wrappers: vec![(
                        format!("{opaque}::{with_fn}::<::{path}, _>({c}, |{c}| {{"),
                        "})?;".to_string(),
                    )],
                    argument: c.clone(),
                    fails_on_zero: true,
                })
            }
            Shape::Shared(inner) => match &**inner {
                Shape::Struct(path) | Shape::DataEnum(path) => {
                    let _ = self.opaque_clone(path, area)?;
                    let opaque = self.opaque_path(area);
                    match parse_shared_ptr(ty) {
                        Some(SharedPtr::Rc) => Ok(ParamPlan {
                            params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                            prelude: vec![format!("let {c} = {opaque}::get_rc::<::{path}>({c})?;")],
                            wrappers: Vec::new(),
                            argument: c.clone(),
                            fails_on_zero: true,
                        }),
                        Some(SharedPtr::RefRc) => Ok(ParamPlan {
                            params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                            prelude: vec![format!("let {c} = {opaque}::get_rc::<::{path}>({c})?;")],
                            wrappers: Vec::new(),
                            argument: format!("&{c}"),
                            fails_on_zero: true,
                        }),
                        Some(SharedPtr::Arc) => Ok(ParamPlan {
                            params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                            prelude: vec![format!("let {c} = {opaque}::get_arc::<::{path}>({c})?;")],
                            wrappers: Vec::new(),
                            argument: c.clone(),
                            fails_on_zero: true,
                        }),
                        Some(SharedPtr::RefArc) => Ok(ParamPlan {
                            params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                            prelude: vec![format!("let {c} = {opaque}::get_arc::<::{path}>({c})?;")],
                            wrappers: Vec::new(),
                            argument: format!("&{c}"),
                            fails_on_zero: true,
                        }),
                        _ => Err(format!("shared parameter `{ty}` is not in this wave")),
                    }
                }
                _ => Err(format!("shared parameter `{ty}` is not in this wave")),
            },
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Shared(_)) => {
                let Shape::Shared(target) = &**inner else {
                    unreachable!()
                };
                match &**target {
                    Shape::Struct(path) | Shape::DataEnum(path) => {
                        let _ = self.opaque_clone(path, area)?;
                        let opaque = self.opaque_path(area);
                        match parse_shared_ptr(ty) {
                            Some(SharedPtr::RefRc) => Ok(ParamPlan {
                                params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                                prelude: vec![format!("let {c} = {opaque}::get_rc::<::{path}>({c})?;")],
                                wrappers: Vec::new(),
                                argument: format!("&{c}"),
                                fails_on_zero: true,
                            }),
                            Some(SharedPtr::RefArc) => Ok(ParamPlan {
                                params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                                prelude: vec![format!("let {c} = {opaque}::get_arc::<::{path}>({c})?;")],
                                wrappers: Vec::new(),
                                argument: format!("&{c}"),
                                fails_on_zero: true,
                            }),
                            _ => Err(format!("borrowed shared parameter `{ty}` is not in this wave")),
                        }
                    }
                    _ => Err(format!("borrowed shared parameter `{ty}` is not in this wave")),
                }
            }
            Shape::Interface(path) => self.interface_param(&c, ty, path, area, false),
            Shape::Ref {
                inner,
                mutable: _,
            } if matches!(**inner, Shape::Interface(_)) => {
                let Shape::Interface(path) = &**inner else {
                    unreachable!()
                };
                self.interface_param(&c, ty, path, area, false)
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Option(_)) => {
                let inner_ty = ty.trim().strip_prefix('&').unwrap_or(ty).trim();
                let mut plan = self.param(name, inner_ty, inner, area, used)?;
                let arg = plan.argument;
                plan.prelude.push(format!("let {c}_opt = {arg};"));
                plan.argument = format!("&{c}_opt");
                Ok(plan)
            }
            Shape::Option(inner) => {
                let has = safe_name(&format!("has_{name}"), used);
                let has_param = CParam {
                    name: has.clone(),
                    ty: ctype("bool", "bool"),
                    zero: "false".to_string(),
                };
                let inner_ty = option_inner(ty);
                match &**inner {
                    Shape::Prim(kind) => {
                        let ty = prim(kind).ok_or_else(|| format!("a {kind} has no C form"))?;
                        let expr = match *kind {
                            "usize" => format!("if {has} {{ Some(shim::index({c})?) }} else {{ None }}"),
                            "isize" => format!("if {has} {{ Some(shim::signed_index({c})?) }} else {{ None }}"),
                            "char" => format!("if {has} {{ Some(shim::character({c})?) }} else {{ None }}"),
                            _ => format!("{has}.then_some({c})"),
                        };
                        Ok(ParamPlan {
                            params: vec![has_param, plain(ty)],
                            prelude: Vec::new(),
                            wrappers: Vec::new(),
                            argument: expr,
                            fails_on_zero: false,
                        })
                    }
                    Shape::Duration => Ok(ParamPlan {
                        params: vec![has_param, plain(ctype("i64", "int64_t"))],
                        prelude: vec![format!(
                            "let {c} = if {has} {{ Some(shim::duration({c})?) }} else {{ None }};"
                        )],
                        wrappers: Vec::new(),
                        argument: c.clone(),
                        fails_on_zero: false,
                    }),
                    Shape::Enum(path) => {
                        let (from, _) = self.enum_conversion(path, area)?;
                        Ok(ParamPlan {
                            params: vec![has_param, plain(ctype("i32", "int32_t"))],
                            prelude: vec![format!(
                                "let {c} = if {has} {{ Some({from}({c})?) }} else {{ None }};"
                            )],
                            wrappers: Vec::new(),
                            argument: c.clone(),
                            fails_on_zero: false,
                        })
                    }
                    Shape::Class {
                        path,
                        by: ClassUse::Ref,
                    } => {
                        self.class_reachable(path, area)?;
                        Ok(ParamPlan {
                            params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                            prelude: vec![format!(
                                "let {c} = shim::optional_object::<::{path}>({c})?;"
                            )],
                            wrappers: Vec::new(),
                            argument: c.clone(),
                            fails_on_zero: false,
                        })
                    }
                    Shape::Ref {
                        inner: class,
                        mutable: false,
                    } if matches!(
                        **class,
                        Shape::Class {
                            by: ClassUse::Object,
                            ..
                        }
                    ) =>
                    {
                        let Shape::Class { path, .. } = &**class else {
                            unreachable!()
                        };
                        self.class_reachable(path, area)?;
                        Ok(ParamPlan {
                            params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                            prelude: vec![format!(
                                "let {c} = shim::optional_object::<::{path}>({c})?;"
                            )],
                            wrappers: Vec::new(),
                            argument: format!("{c}.as_deref()"),
                            fails_on_zero: false,
                        })
                    }
                    Shape::Struct(path) => {
                        if let Ok((mirror, c_name)) = self.mirror(path, area) {
                            Ok(ParamPlan {
                                params: vec![
                                    has_param,
                                    plain(CType {
                                        rust: mirror,
                                        c: c_name,
                                    }),
                                ],
                                prelude: vec![format!(
                                    "let {c} = if {has} {{ Some({c}.into_rust()?) }} else {{ None }};"
                                )],
                                wrappers: Vec::new(),
                                argument: c.clone(),
                                fails_on_zero: false,
                            })
                        } else {
                            let is_clone = self.opaque_clone(path, area)?;
                            let opaque = self.opaque_path(area);
                            let fetch = if is_clone {
                                "optional_clone_value"
                            } else {
                                "optional_take"
                            };
                            Ok(ParamPlan {
                                params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                                prelude: vec![format!(
                                    "let {c} = {opaque}::{fetch}::<::{path}>({c})?;"
                                )],
                                wrappers: Vec::new(),
                                argument: c.clone(),
                                fails_on_zero: false,
                            })
                        }
                    }
                    Shape::DataEnum(path) => {
                        let is_clone = self.opaque_clone(path, area)?;
                        let opaque = self.opaque_path(area);
                        let fetch = if is_clone {
                            "optional_clone_value"
                        } else {
                            "optional_take"
                        };
                        Ok(ParamPlan {
                            params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                            prelude: vec![format!(
                                "let {c} = {opaque}::{fetch}::<::{path}>({c})?;"
                            )],
                            wrappers: Vec::new(),
                            argument: c.clone(),
                            fails_on_zero: false,
                        })
                    }
                    Shape::Ref { inner: target, mutable }
                        if matches!(**target, Shape::Struct(_) | Shape::DataEnum(_)) =>
                    {
                        let path = match &**target {
                            Shape::Struct(path) | Shape::DataEnum(path) => path,
                            _ => unreachable!(),
                        };
                        if *mutable && is_static_mut_ref(&inner_ty) {
                            return Err(format!("`Option<&'static mut {path}>` is not in this wave"));
                        }
                        if !*mutable && is_static_ref(&inner_ty) {
                            let _ = self.opaque_clone(path, area)?;
                            let opaque = self.opaque_path(area);
                            return Ok(ParamPlan {
                                params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                                prelude: vec![format!(
                                    "let {c} = {opaque}::optional_get_static::<::{path}>({c})?;"
                                )],
                                wrappers: Vec::new(),
                                argument: c.clone(),
                                fails_on_zero: false,
                            });
                        }
                        if !*mutable && matches!(**target, Shape::Struct(_)) {
                            if let Ok((mirror, c_name)) = self.mirror(path, area) {
                                return Ok(ParamPlan {
                                    params: vec![
                                        has_param,
                                        plain(CType {
                                            rust: mirror,
                                            c: c_name,
                                        }),
                                    ],
                                    prelude: vec![format!(
                                        "let {c} = if {has} {{ Some({c}.into_rust()?) }} else {{ None }};"
                                    )],
                                    wrappers: Vec::new(),
                                    argument: format!("{c}.as_ref()"),
                                    fails_on_zero: false,
                                });
                            }
                        }
                        let _ = self.opaque_clone(path, area)?;
                        let opaque = self.opaque_path(area);
                        let with_fn = if *mutable {
                            "optional_with_mut"
                        } else {
                            "optional_with"
                        };
                        Ok(ParamPlan {
                            params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                            prelude: Vec::new(),
                            wrappers: vec![(
                                format!("{opaque}::{with_fn}::<::{path}, _>({c}, |{c}| {{"),
                                "})?;".to_string(),
                            )],
                            argument: c.clone(),
                            fails_on_zero: false,
                        })
                    }
                    Shape::Shared(target)
                        if matches!(**target, Shape::Struct(_) | Shape::DataEnum(_)) =>
                    {
                        let path = match &**target {
                            Shape::Struct(path) | Shape::DataEnum(path) => path,
                            _ => unreachable!(),
                        };
                        let _ = self.opaque_clone(path, area)?;
                        let opaque = self.opaque_path(area);
                        match parse_shared_ptr(&inner_ty) {
                            Some(SharedPtr::Rc) => Ok(ParamPlan {
                                params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                                prelude: vec![format!(
                                    "let {c} = {opaque}::optional_get_rc::<::{path}>({c})?;"
                                )],
                                wrappers: Vec::new(),
                                argument: c.clone(),
                                fails_on_zero: false,
                            }),
                            Some(SharedPtr::Arc) => Ok(ParamPlan {
                                params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                                prelude: vec![format!(
                                    "let {c} = {opaque}::optional_get_arc::<::{path}>({c})?;"
                                )],
                                wrappers: Vec::new(),
                                argument: c.clone(),
                                fails_on_zero: false,
                            }),
                            _ => Err(format!("an optional {inner_ty} is not in this wave")),
                        }
                    }
                    Shape::Interface(path) => self.interface_param(&c, &inner_ty, path, area, true),
                    Shape::Ref {
                        inner: target,
                        mutable: _,
                    } if matches!(**target, Shape::Interface(_)) => {
                        let Shape::Interface(path) = &**target else {
                            unreachable!()
                        };
                        self.interface_param(&c, &inner_ty, path, area, true)
                    }
                    url if is_url(url) => {
                        let length = safe_name(&format!("{c}_length"), used);
                        Ok(ParamPlan {
                            params: vec![
                                has_param,
                                CParam { name: c.clone(), ty: ctype("*const c_char", "const char*"), zero: "std::ptr::null()".to_string() },
                                CParam { name: length.clone(), ty: ctype("i64", "int64_t"), zero: "0".to_string() },
                            ],
                            prelude: vec![format!(
                                "let {c} = if {has} {{ Some(shim::parsed({}unsafe {{ shim::text({c}, {length}) }}?{})?) }} else {{ None }};", if foreign(url).is_some_and(crate::items::names_locale) { "shim::tag(" } else { "" }, if foreign(url).is_some_and(crate::items::names_locale) { ")" } else { "" }
                            )],
                            wrappers: Vec::new(),
                            argument: if inner_ty.trim_start().starts_with('&') { format!("{c}.as_ref()") } else { c.clone() },
                            fails_on_zero: false,
                        })
                    }
                    text if is_text(text) => {
                        let compact: String =
                            inner_ty.chars().filter(|ch| !ch.is_whitespace()).collect();
                        let convert = match compact.as_str() {
                            "&str" => "",
                            "String" => ".map(str::to_owned)",
                            _ => return Err(format!("optional text written as `{ty}`")),
                        };
                        let length = safe_name(&format!("{c}_length"), used);
                        Ok(ParamPlan {
                            params: vec![
                                has_param,
                                CParam { name: c.clone(), ty: ctype("*const c_char", "const char*"), zero: "std::ptr::null()".to_string() },
                                CParam { name: length.clone(), ty: ctype("i64", "int64_t"), zero: "0".to_string() },
                            ],
                            prelude: vec![format!(
                                "let {c} = if {has} {{ Some(unsafe {{ shim::text({c}, {length}) }}?) }} else {{ None }};"
                            )],
                            wrappers: Vec::new(),
                            argument: format!("{c}{convert}"),
                            fails_on_zero: false,
                        })
                    }
                    other => Err(format!("an optional {} is not in this wave", other.text())),
                }
            }
            Shape::Callback {
                kind,
                params: inputs,
                output,
            } => self.callback_param(&c, ty, kind, inputs, output, area, used),
            Shape::Ref { inner, mutable } if matches!(**inner, Shape::Slice(_)) => {
                if is_static_ref(ty) || is_static_mut_ref(ty) {
                    return Err(format!("`{ty}` is not in this wave"));
                }
                let Shape::Slice(item) = &**inner else {
                    unreachable!()
                };
                self.sequence_param(&c, name, item, *mutable, false, area, used)
            }
            // What the framework walks through once is a sequence of the caller.
            Shape::Iter(item) if ty.trim_start().starts_with("impl ") => {
                let mut plan = self.sequence_param(&c, name, item, false, true, area, used)?;
                if !ty.contains("IntoIterator") {
                    plan.argument.push_str(".into_iter()");
                }
                Ok(plan)
            }
            Shape::Vec(item) if ty.trim_start().starts_with("Vec<") => {
                self.sequence_param(&c, name, item, false, true, area, used)
            }
            Shape::Array(item, length) => self.array_param(&c, item, length, false),
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Array(..)) => {
                if is_static_ref(ty) {
                    return Err(format!("`{ty}` is not in this wave"));
                }
                let Shape::Array(item, length) = &**inner else {
                    unreachable!()
                };
                self.array_param(&c, item, length, true)
            }
            other => Err(format!(
                "a parameter of the shape {} is not in this wave",
                other.text()
            )),
        }
    }

    fn interface_param(
        &self,
        c: &str,
        ty: &str,
        path: &str,
        area: &str,
        optional: bool,
    ) -> Plan<ParamPlan> {
        self.interface_reachable(path, area)?;
        let (ptr, bounds) = parse_dyn_ptr(ty)
            .ok_or_else(|| format!("interface parameter `{ty}` is not in this wave"))?;
        let opaque = self.opaque_path(area);
        let dyn_ty = format!("dyn ::{path}{bounds}");
        let param = CParam {
            name: c.to_string(),
            ty: ctype("FerroHandle", "FerroHandle"),
            zero: "0".to_string(),
        };
        let fails_on_zero = !optional;
        match ptr {
            DynPtr::Rc => {
                let get = if optional { "optional_get_rc_dyn" } else { "get_rc_dyn" };
                Ok(ParamPlan {
                    params: vec![param],
                    prelude: vec![format!("let {c} = {opaque}::{get}::<{dyn_ty}>({c})?;")],
                    wrappers: Vec::new(),
                    argument: c.to_string(),
                    fails_on_zero,
                })
            }
            DynPtr::RefRc => {
                let get = if optional { "optional_get_rc_dyn" } else { "get_rc_dyn" };
                Ok(ParamPlan {
                    params: vec![param],
                    prelude: vec![format!("let {c} = {opaque}::{get}::<{dyn_ty}>({c})?;")],
                    wrappers: Vec::new(),
                    argument: if optional {
                        format!("{c}.as_ref()")
                    } else {
                        format!("&{c}")
                    },
                    fails_on_zero,
                })
            }
            DynPtr::Arc => {
                let get = if optional { "optional_get_arc_dyn" } else { "get_arc_dyn" };
                Ok(ParamPlan {
                    params: vec![param],
                    prelude: vec![format!("let {c} = {opaque}::{get}::<{dyn_ty}>({c})?;")],
                    wrappers: Vec::new(),
                    argument: c.to_string(),
                    fails_on_zero,
                })
            }
            DynPtr::RefArc => {
                let get = if optional { "optional_get_arc_dyn" } else { "get_arc_dyn" };
                Ok(ParamPlan {
                    params: vec![param],
                    prelude: vec![format!("let {c} = {opaque}::{get}::<{dyn_ty}>({c})?;")],
                    wrappers: Vec::new(),
                    argument: if optional {
                        format!("{c}.as_ref()")
                    } else {
                        format!("&{c}")
                    },
                    fails_on_zero,
                })
            }
            DynPtr::Ref => {
                let with_fn = if optional { "optional_with_dyn" } else { "with_dyn" };
                Ok(ParamPlan {
                    params: vec![param],
                    prelude: Vec::new(),
                    wrappers: vec![(
                        format!("{opaque}::{with_fn}::<{dyn_ty}, _>({c}, |{c}| {{"),
                        "})?;".to_string(),
                    )],
                    argument: c.to_string(),
                    fails_on_zero,
                })
            }
            DynPtr::RefMut => {
                let with_fn = if optional {
                    "optional_with_mut_dyn"
                } else {
                    "with_mut_dyn"
                };
                Ok(ParamPlan {
                    params: vec![param],
                    prelude: Vec::new(),
                    wrappers: vec![(
                        format!("{opaque}::{with_fn}::<{dyn_ty}, _>({c}, |{c}| {{"),
                        "})?;".to_string(),
                    )],
                    argument: c.to_string(),
                    fails_on_zero,
                })
            }
            DynPtr::Box => Err(format!("owned Box<dyn {path}> parameter is not in this wave")),
        }
    }

    fn text_param(&self, c: &str, ty: &str, used: &mut HashSet<String>) -> Plan<ParamPlan> {
        let argument = Self::text_argument(ty, c)
            .ok_or_else(|| format!("text written as `{ty}` is not in this wave"))?;
        let length = safe_name(&format!("{c}_length"), used);
        Ok(ParamPlan {
            params: vec![
                CParam {
                    name: c.to_string(),
                    ty: ctype("*const c_char", "const char*"),
                    zero: "std::ptr::null()".to_string(),
                },
                CParam {
                    name: length.clone(),
                    ty: ctype("i64", "int64_t"),
                    zero: "1".to_string(),
                },
            ],
            prelude: vec![format!(
                "let {c} = unsafe {{ shim::text({c}, {length}) }}?;"
            )],
            wrappers: Vec::new(),
            argument,
            fails_on_zero: true,
        })
    }

    /// A closure parameter: a C function pointer with user data and a release function (#2098).
    /// The closure calls the function with the user data; the framework drops the closure when it
    /// is done with it, which releases the user data.
    #[allow(clippy::too_many_arguments)]
    fn callback_param(
        &self,
        c: &str,
        ty: &str,
        kind: &str,
        inputs: &[Shape],
        output: &Shape,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<ParamPlan> {
        let compact: String = ty.chars().filter(|ch| !ch.is_whitespace()).collect();
        if kind == "fn" || compact.contains("Send") || compact.contains("Sync") {
            return Err(format!("a closure written as `{ty}`"));
        }
        let wrap = if compact.starts_with("Box<dyn") {
            "Box::new"
        } else if compact.starts_with("Rc<dyn") || compact.starts_with("std::rc::Rc<dyn") {
            "std::rc::Rc::new"
        } else if compact.starts_with("&dyn") {
            "&"
        } else if compact.starts_with("impl")
            || (compact.len() == 1 && compact.chars().all(|ch| ch.is_ascii_uppercase()))
        {
            ""
        } else {
            return Err(format!("a closure written as `{ty}`"));
        };
        let mut c_args = vec![("*mut std::ffi::c_void".to_string(), "void*".to_string())];
        let mut closure_params = Vec::new();
        let mut call_args = vec![format!("{c}.user_data()")];
        for (index, input) in inputs.iter().enumerate() {
            let arg = format!("a{index}");
            match input {
                Shape::Prim(prim_kind) => {
                    let form = prim(prim_kind).ok_or("no C form")?;
                    c_args.push((form.rust.clone(), form.c.clone()));
                    closure_params.push(format!("{arg}: {prim_kind}"));
                    call_args.push(match *prim_kind {
                        "usize" => format!("shim::count({arg})"),
                        "isize" => format!("{arg} as i64"),
                        "char" => format!("u32::from({arg})"),
                        _ => arg.clone(),
                    });
                }
                text if is_text(text) => {
                    c_args.push((
                        "*const std::ffi::c_char".to_string(),
                        "const char*".to_string(),
                    ));
                    c_args.push(("i64".to_string(), "int64_t".to_string()));
                    closure_params.push(format!(
                        "{arg}: {}",
                        if matches!(text, Shape::String) {
                            "String"
                        } else {
                            "&str"
                        }
                    ));
                    call_args.push(format!("{arg}.as_ptr().cast::<std::ffi::c_char>()"));
                    call_args.push(format!("{arg}.len() as i64"));
                }
                Shape::Enum(path) => {
                    let (_, to) = self.enum_conversion(path, area)?;
                    c_args.push(("i32".to_string(), "int32_t".to_string()));
                    closure_params.push(format!("{arg}: ::{path}"));
                    call_args.push(format!("{to}({arg})"));
                }
                Shape::Ref {
                    inner,
                    mutable: false,
                } if matches!(**inner, Shape::Enum(_)) => {
                    let Shape::Enum(path) = &**inner else {
                        unreachable!()
                    };
                    let (_, to) = self.enum_conversion(path, area)?;
                    c_args.push(("i32".to_string(), "int32_t".to_string()));
                    closure_params.push(format!("{arg}: &::{path}"));
                    call_args.push(format!("{to}(*{arg})"));
                }
                other => return Err(format!("a closure that takes {}", other.text())),
            }
        }
        let (return_rust, return_c) = match output {
            Shape::Unit => (String::new(), "void".to_string()),
            Shape::Prim(prim_kind) if plain_prim(prim_kind) => {
                let form = prim(prim_kind).ok_or("no C form")?;
                (format!(" -> {}", form.rust), form.c)
            }
            other => return Err(format!("a closure that returns {}", other.text())),
        };
        let data = safe_name(&format!("{c}_data"), used);
        let release = safe_name(&format!("{c}_release"), used);
        let pointer = format!(
            "Option<unsafe extern \"C\" fn({}){return_rust}>",
            c_args
                .iter()
                .map(|(rust, _)| rust.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        let c_pointer = format!(
            "{return_c} (*)({})",
            c_args
                .iter()
                .map(|(_, c)| c.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        Ok(ParamPlan {
            params: vec![
                CParam { name: c.to_string(), ty: CType { rust: pointer, c: c_pointer }, zero: "None".to_string() },
                CParam {
                    name: data.clone(),
                    ty: ctype("*mut std::ffi::c_void", "void*"),
                    zero: "std::ptr::null_mut()".to_string(),
                },
                CParam { name: release.clone(), ty: ctype("shim::FerroReleaseFn", "FerroReleaseFn"), zero: "None".to_string() },
            ],
            prelude: vec![
                format!("let {c} = unsafe {{ shim::callback({c}, {data}, {release}) }}?;"),
                format!(
                    "let {c} = move |{}| {{\n            let function = {c}.function();\n            unsafe {{ function({}) }}\n        }};",
                    closure_params.join(", "),
                    call_args.join(", ")
                ),
            ],
            wrappers: Vec::new(),
            argument: if wrap.is_empty() {
                c.to_string()
            } else if wrap == "&" {
                format!("&{c}")
            } else {
                format!("{wrap}({c})")
            },
            fails_on_zero: true,
        })
    }

    /// A sequence in: a pointer and a count, borrowed with no copy (`&[T]`, `&mut [T]` changed in
    /// place), or copied once where the framework takes ownership (`Vec<T>`) or the items are C
    /// structs.
    #[allow(clippy::too_many_arguments)]
    fn sequence_param(
        &self,
        c: &str,
        name: &str,
        item: &Shape,
        mutable: bool,
        owned: bool,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<ParamPlan> {
        let count = safe_name(&format!("{name}_count"), used);
        let count_param = CParam {
            name: count.clone(),
            ty: ctype("i64", "int64_t"),
            zero: "0".to_string(),
        };
        match item {
            Shape::Prim(kind) if plain_prim(kind) => {
                let ty = prim(kind).ok_or("no C form")?;
                let (rust, c_ty, call) = if mutable {
                    (
                        format!("*mut {}", ty.rust),
                        format!("{}*", ty.c),
                        "slice_mut",
                    )
                } else {
                    (
                        format!("*const {}", ty.rust),
                        format!("const {}*", ty.c),
                        "slice",
                    )
                };
                Ok(ParamPlan {
                    params: vec![
                        CParam {
                            name: c.to_string(),
                            zero: zero_of(&ctype(&rust, "")),
                            ty: CType { rust, c: c_ty },
                        },
                        count_param,
                    ],
                    prelude: vec![format!(
                        "let {c} = unsafe {{ shim::{call}({c}, {count}) }}?;"
                    )],
                    wrappers: Vec::new(),
                    argument: if owned {
                        format!("{c}.to_vec()")
                    } else {
                        c.to_string()
                    },
                    fails_on_zero: false,
                })
            }
            Shape::Struct(path) if !mutable => {
                if let Ok((mirror, c_name)) = self.mirror(path, area) {
                    Ok(ParamPlan {
                        params: vec![
                            CParam {
                                name: c.to_string(),
                                ty: CType { rust: format!("*const {mirror}"), c: format!("const {c_name}*") },
                                zero: "std::ptr::null()".to_string(),
                            },
                            count_param,
                        ],
                        prelude: vec![format!(
                            "let {c} = unsafe {{ shim::slice({c}, {count}) }}?.iter().map(|item| item.into_rust()).collect::<shim::Outcome<Vec<_>>>()?;"
                        )],
                        wrappers: Vec::new(),
                        argument: if owned { c.to_string() } else { format!("&{c}") },
                        fails_on_zero: false,
                    })
                } else {
                    let is_clone = self.opaque_clone(path, area)?;
                    let opaque = self.opaque_path(area);
                    let fetch = if is_clone { "clone_value" } else { "take" };
                    Ok(ParamPlan {
                        params: vec![
                            CParam {
                                name: c.to_string(),
                                ty: ctype("*const FerroHandle", "const FerroHandle*"),
                                zero: "std::ptr::null()".to_string(),
                            },
                            count_param,
                        ],
                        prelude: vec![format!(
                            "let {c} = unsafe {{ shim::slice({c}, {count}) }}?.iter().map(|&h| {opaque}::{fetch}::<::{path}>(h)).collect::<shim::Outcome<Vec<_>>>()?;"
                        )],
                        wrappers: Vec::new(),
                        argument: if owned { c.to_string() } else { format!("&{c}") },
                        fails_on_zero: false,
                    })
                }
            }
            Shape::Enum(path) if !mutable => {
                let (from, _) = self.enum_conversion(path, area)?;
                Ok(ParamPlan {
                    params: vec![
                        CParam {
                            name: c.to_string(),
                            ty: ctype("*const i32", "const int32_t*"),
                            zero: "std::ptr::null()".to_string(),
                        },
                        count_param,
                    ],
                    prelude: vec![format!(
                        "let {c} = unsafe {{ shim::slice({c}, {count}) }}?.iter().map(|&v| {from}(v)).collect::<shim::Outcome<Vec<_>>>()?;"
                    )],
                    wrappers: Vec::new(),
                    argument: if owned { c.to_string() } else { format!("&{c}") },
                    fails_on_zero: false,
                })
            }
            Shape::Class {
                path,
                by: ClassUse::Ref,
            } if !mutable => {
                self.class_reachable(path, area)?;
                Ok(ParamPlan {
                    params: vec![
                        CParam {
                            name: c.to_string(),
                            ty: ctype("*const FerroHandle", "const FerroHandle*"),
                            zero: "std::ptr::null()".to_string(),
                        },
                        count_param,
                    ],
                    prelude: vec![format!(
                        "let {c} = unsafe {{ shim::slice({c}, {count}) }}?.iter().map(|&h| shim::object::<::{path}>(h)).collect::<shim::Outcome<Vec<_>>>()?;"
                    )],
                    wrappers: Vec::new(),
                    argument: if owned { c.to_string() } else { format!("&{c}") },
                    fails_on_zero: false,
                })
            }
            other => Err(format!(
                "a sequence of {} is not in this wave",
                other.text()
            )),
        }
    }

    /// An array of numbers in, by pointer (`const float* name` for a `[f32; 4]`).
    fn array_param(
        &self,
        c: &str,
        item: &Shape,
        length: &str,
        by_reference: bool,
    ) -> Plan<ParamPlan> {
        let Shape::Prim(kind) = item else {
            return Err("an array of values that are not numbers".to_string());
        };
        let ty = prim(kind)
            .filter(|_| plain_prim(kind))
            .ok_or("an array of values that are not numbers")?;
        let length = crate::items::integer_of(length)
            .ok_or_else(|| format!("an array of {length} items"))?;
        if matches!(*kind, "u8" | "u16") {
            let count = format!("{c}_count");
            return Ok(ParamPlan {
                params: vec![
                    CParam {
                        name: c.to_string(),
                        ty: CType {
                            rust: format!("*const {}", ty.rust),
                            c: format!("const {}*", ty.c),
                        },
                        zero: "std::ptr::null()".to_string(),
                    },
                    CParam {
                        name: count.clone(),
                        ty: CType {
                            rust: "i64".to_string(),
                            c: "int64_t".to_string(),
                        },
                        zero: "0".to_string(),
                    },
                ],
                prelude: vec![format!(
                    "let {c}: [{}; {length}] = unsafe {{ shim::slice({c}, {count}) }}?.try_into().map_err(|_| shim::fault(shim::FERRO_INVALID_ARGUMENT, \"the array length does not match\"))?;",
                    ty.rust
                )],
                wrappers: Vec::new(),
                argument: if by_reference {
                    format!("&{c}")
                } else {
                    c.to_string()
                },
                fails_on_zero: length > 0,
            });
        }
        Ok(ParamPlan {
            params: vec![CParam {
                name: c.to_string(),
                ty: CType {
                    rust: format!("*const [{}; {length}]", ty.rust),
                    c: format!("const {}*", ty.c),
                },
                zero: "std::ptr::null()".to_string(),
            }],
            prelude: vec![format!("let {c} = *unsafe {{ shim::value({c}) }}?;")],
            wrappers: Vec::new(),
            argument: if by_reference {
                format!("&{c}")
            } else {
                c.to_string()
            },
            fails_on_zero: true,
        })
    }

    /// A sequence out: the caller's buffer (the two-call form), or a view the result is moved
    /// into (`FerroSlice`, the `_view` form).
    fn sequence_output(
        &self,
        ty: &str,
        item: &Shape,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<OutPlan> {
        enum SeqItem {
            Plain(String, String),
            Mirror(String, String),
            Enum(String),
            Class,
            Opaque { is_clone: bool, path: String },
            Interface(String, &'static str),
        }
        let moved = ty.trim_start().starts_with("Vec<");
        let kind = match item {
            Shape::Prim(kind) if plain_prim(kind) => {
                let ty = prim(kind).ok_or("no C form")?;
                SeqItem::Plain(ty.rust, ty.c)
            }
            Shape::Struct(path) => {
                if let Ok((mirror, c_name)) = self.mirror(path, area) {
                    SeqItem::Mirror(mirror, c_name)
                } else {
                    let is_clone = self.opaque_clone(path, area)?;
                    if !moved && !is_clone {
                        return Err(format!("borrowed sequence of non-Clone {path}"));
                    }
                    SeqItem::Opaque { is_clone, path: path.clone() }
                }
            }
            Shape::DataEnum(path) => {
                let is_clone = self.opaque_clone(path, area)?;
                if !moved && !is_clone {
                    return Err(format!("borrowed sequence of non-Clone {path}"));
                }
                SeqItem::Opaque { is_clone, path: path.clone() }
            }
            Shape::Enum(path) => {
                let (_, to) = self.enum_conversion(path, area)?;
                SeqItem::Enum(to)
            }
            Shape::Class {
                by: ClassUse::Ref, ..
            } => SeqItem::Class,
            Shape::Interface(path) => {
                self.interface_reachable(path, area)?;
                let pointer = ["Rc", "Arc"].into_iter().find(|pointer| ty.contains(&format!("{pointer}<dyn")));
                match pointer {
                    Some(pointer) if !ty.contains('+') => SeqItem::Interface(format!("dyn ::{path}"), pointer),
                    _ => return Err(format!("a sequence of objects written as `{ty}` is not in this wave")),
                }
            }
            other => {
                return Err(format!(
                    "a sequence of {} is not in this wave",
                    other.text()
                ))
            }
        };
        let (item_rust, item_c) = match &kind {
            SeqItem::Plain(r, c) | SeqItem::Mirror(r, c) => (r.clone(), c.clone()),
            SeqItem::Enum(_) => ("i32".to_string(), "int32_t".to_string()),
            SeqItem::Class | SeqItem::Opaque { .. } | SeqItem::Interface(..) => {
                ("FerroHandle".to_string(), "FerroHandle".to_string())
            }
        };
        if self.plan_form.get() == PlanForm::View {
            if !matches!(kind, SeqItem::Plain(..) | SeqItem::Mirror(..)) {
                return Err("view form only for plain and C-struct sequences".to_string());
            }
            let out = out_name("out", used);
            let memory = format!("{}::memory", self.area_path("base", area));
            let slice = if area == "base" {
                "crate::FerroSlice".to_string()
            } else {
                "::ferroui_capi_base::FerroSlice".to_string()
            };
            let items = match &kind {
                SeqItem::Mirror(mirror, _) => {
                    format!("result.iter().map({mirror}::from_rust).collect::<Vec<_>>()")
                }
                SeqItem::Plain(..) if moved => "result".to_string(),
                SeqItem::Plain(..) => "result.to_vec()".to_string(),
                _ => unreachable!(),
            };
            return Ok(OutPlan {
                params: vec![CParam {
                    name: out.clone(),
                    ty: CType {
                        rust: format!("*mut {slice}"),
                        c: "FerroSlice*".to_string(),
                    },
                    zero: "std::ptr::null_mut()".to_string(),
                }],
                checks: vec![format!("let {out} = unsafe {{ shim::out({out}) }}?;")],
                writes: vec![format!("{memory}::view({items}, {out})?;")],
            });
        }
        let buffer = out_name("buffer", used);
        let capacity = out_name("capacity", used);
        let count = out_name("count", used);
        let opaque = self.opaque_path(area);
        let write = match &kind {
            SeqItem::Mirror(mirror, _) => {
                format!("{buffer}.set(result.iter().map({mirror}::from_rust))?;")
            }
            SeqItem::Plain(..) => {
                if ty.trim_start().starts_with('&') {
                    format!("{buffer}.copy(result)?;")
                } else {
                    format!("{buffer}.copy(&result)?;")
                }
            }
            SeqItem::Enum(to) => format!("{buffer}.set(result.iter().copied().map({to}))?;"),
            SeqItem::Class => format!(
                "let handles: Vec<FerroHandle> = result.iter().map(shim::handle).collect::<shim::Outcome<Vec<_>>>()?; {buffer}.copy(&handles)?;"
            ),
            SeqItem::Interface(dyn_ty, pointer) => format!(
                "{buffer}.set(result.iter().map(|item| {opaque}::insert_{}_dyn::<{dyn_ty}>(item.clone())))?;",
                pointer.to_lowercase()
            ),
            SeqItem::Opaque { is_clone, path } => {
                if moved {
                    format!("{buffer}.set(result.into_iter().map({opaque}::insert::<::{path}>))?;")
                } else {
                    debug_assert!(*is_clone);
                    format!(
                        "{buffer}.set(result.iter().cloned().map({opaque}::insert::<::{path}>))?;"
                    )
                }
            }
        };
        Ok(OutPlan {
            params: vec![
                CParam {
                    name: buffer.clone(),
                    ty: CType {
                        rust: format!("*mut {item_rust}"),
                        c: format!("{item_c}*"),
                    },
                    zero: "std::ptr::null_mut()".to_string(),
                },
                CParam {
                    name: capacity.clone(),
                    ty: ctype("i64", "int64_t"),
                    zero: "-1".to_string(),
                },
                CParam {
                    name: count.clone(),
                    ty: ctype("*mut i64", "int64_t*"),
                    zero: "std::ptr::null_mut()".to_string(),
                },
            ],
            checks: vec![format!(
                "let {buffer} = unsafe {{ shim::slice_out({buffer}, {capacity}, {count}) }}?;"
            )],
            writes: vec![write],
        })
    }

    fn interface_output(
        &self,
        ty: &str,
        path: &str,
        area: &str,
        optional: bool,
        used: &mut HashSet<String>,
    ) -> Plan<OutPlan> {
        self.interface_reachable(path, area)?;
        let (ptr, bounds) = parse_dyn_ptr(ty)
            .ok_or_else(|| format!("interface result `{ty}` is not in this wave"))?;
        if self.plan_form.get() == PlanForm::Buffer
            && !optional
            && path == "ferroui_base::platform::ILockedFramebuffer"
            && matches!(ptr, DynPtr::Rc)
        {
            let lock = out_name("lock", used);
            let buffer = out_name("buffer", used);
            let memory = if area == "base" {
                "crate::memory"
            } else {
                "::ferroui_capi_base::memory"
            };
            return Ok(OutPlan {
                params: vec![
                    CParam {
                        name: lock.clone(),
                        ty: ctype("*mut FerroHandle", "FerroHandle*"),
                        zero: "std::ptr::null_mut()".to_string(),
                    },
                    CParam {
                        name: buffer.clone(),
                        ty: ctype("*mut shim::FerroBuffer", "FerroBuffer*"),
                        zero: "std::ptr::null_mut()".to_string(),
                    },
                ],
                checks: vec![
                    format!("let {lock} = unsafe {{ shim::out({lock}) }}?;"),
                    format!("let {buffer} = unsafe {{ shim::out({buffer}) }}?;"),
                ],
                writes: vec![format!(
                    "{memory}::lock_framebuffer_buffer(result, {lock}, {buffer});"
                )],
            });
        }
        let opaque = self.opaque_path(area);
        let dyn_ty = format!("dyn ::{path}{bounds}");
        let name = out_name("out", used);
        let param = CParam {
            name: name.clone(),
            ty: ctype("*mut FerroHandle", "FerroHandle*"),
            zero: "std::ptr::null_mut()".to_string(),
        };
        let base_dyn_ty = format!("dyn ::{path}");
        let insert_expr = match (ptr, optional, !bounds.is_empty()) {
            (DynPtr::Rc, false, false) => format!("{opaque}::insert_rc_dyn::<{dyn_ty}>(result)"),
            (DynPtr::Rc, false, true) => {
                format!("{opaque}::insert_rc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result, |v| v)")
            }
            (DynPtr::RefRc, false, false) => {
                format!("{opaque}::insert_rc_dyn::<{dyn_ty}>(result.clone())")
            }
            (DynPtr::RefRc, false, true) => {
                format!("{opaque}::insert_rc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result.clone(), |v| v)")
            }
            (DynPtr::Arc, false, false) => format!("{opaque}::insert_arc_dyn::<{dyn_ty}>(result)"),
            (DynPtr::Arc, false, true) => {
                format!("{opaque}::insert_arc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result, |v| v)")
            }
            (DynPtr::RefArc, false, false) => {
                format!("{opaque}::insert_arc_dyn::<{dyn_ty}>(result.clone())")
            }
            (DynPtr::RefArc, false, true) => {
                format!("{opaque}::insert_arc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result.clone(), |v| v)")
            }
            (DynPtr::Box, false, _) => format!("{opaque}::insert_box_dyn::<{dyn_ty}>(result)"),
            (DynPtr::Rc, true, false) => {
                format!("{opaque}::optional_insert_rc_dyn::<{dyn_ty}>(result)")
            }
            (DynPtr::Rc, true, true) => {
                format!("{opaque}::optional_insert_rc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result, |v| v)")
            }
            (DynPtr::RefRc, true, false) => {
                format!("{opaque}::optional_insert_rc_dyn::<{dyn_ty}>(result.cloned())")
            }
            (DynPtr::RefRc, true, true) => {
                format!("{opaque}::optional_insert_rc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result.cloned(), |v| v)")
            }
            (DynPtr::Arc, true, false) => {
                format!("{opaque}::optional_insert_arc_dyn::<{dyn_ty}>(result)")
            }
            (DynPtr::Arc, true, true) => {
                format!("{opaque}::optional_insert_arc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result, |v| v)")
            }
            (DynPtr::RefArc, true, false) => {
                format!("{opaque}::optional_insert_arc_dyn::<{dyn_ty}>(result.cloned())")
            }
            (DynPtr::RefArc, true, true) => {
                format!("{opaque}::optional_insert_arc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result.cloned(), |v| v)")
            }
            (DynPtr::Box, true, _) => {
                format!("{opaque}::optional_insert_box_dyn::<{dyn_ty}>(result)")
            }
            (DynPtr::Ref | DynPtr::RefMut, _, _) => {
                return Err(format!("borrowed &dyn {path} result cannot escape its borrow"))
            }
        };
        Ok(OutPlan {
            params: vec![param],
            checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
            writes: vec![format!("{name}.set({insert_expr});")],
        })
    }

    /// The out-parameters of a result of the shape `shape` (written as `ty`).
    fn output(
        &self,
        ty: &str,
        shape: &Shape,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<OutPlan> {
        let out_param = |ty: CType, used: &mut HashSet<String>| {
            let name = out_name("out", used);
            let param = CParam {
                name: name.clone(),
                ty: CType {
                    rust: format!("*mut {}", ty.rust),
                    c: format!("{}*", ty.c),
                },
                zero: "std::ptr::null_mut()".to_string(),
            };
            (name, param)
        };
        match shape {
            Shape::Unit => Ok(OutPlan {
                params: Vec::new(),
                checks: Vec::new(),
                writes: Vec::new(),
            }),
            Shape::Prim(kind) => {
                let ty = prim(kind).ok_or_else(|| format!("a {kind} has no C form"))?;
                let (name, param) = out_param(ty, used);
                let value = match *kind {
                    "usize" => "shim::count(result)".to_string(),
                    "isize" => "result as i64".to_string(),
                    "char" => "u32::from(result)".to_string(),
                    _ => "result".to_string(),
                };
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set({value});")],
                })
            }
            Shape::Duration => {
                let (name, param) = out_param(ctype("i64", "int64_t"), used);
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set(shim::microseconds(result));")],
                })
            }
            characters if is_characters(ty, characters) => {
                let mut plan = self.sequence_output("&[u16]", &Shape::Prim("u16"), area, used)?;
                for write in &mut plan.writes {
                    *write = write.replace("(result)", "(result.span())").replace("result.to_vec()", "result.span().to_vec()");
                }
                Ok(plan)
            }
            url if is_url(url) => {
                let mut plan = self.output("String", &Shape::String, area, used)?;
                let buffer = plan.params[0].name.clone();
                plan.writes = vec![format!("{buffer}.set({})?;", text_of(url, "result"))];
                Ok(plan)
            }
            Shape::String | Shape::Ref { .. } if is_text(shape) => {
                let compact: String = ty.chars().filter(|ch| !ch.is_whitespace()).collect();
                if !matches!(
                    compact.as_str(),
                    "String"
                        | "&str"
                        | "&'staticstr"
                        | "Rc<str>"
                        | "Arc<str>"
                        | "Box<str>"
                        | "&String"
                ) && !compact.starts_with("Cow<")
                {
                    return Err(format!("text written as `{ty}` is not in this wave"));
                }
                let buffer = out_name("buffer", used);
                let capacity = out_name("capacity", used);
                let length = out_name("length", used);
                Ok(OutPlan {
                    params: vec![
                        CParam { name: buffer.clone(), ty: ctype("*mut c_char", "char*"), zero: "std::ptr::null_mut()".to_string() },
                        CParam { name: capacity.clone(), ty: ctype("i64", "int64_t"), zero: "-1".to_string() },
                        CParam { name: length.clone(), ty: ctype("*mut i64", "int64_t*"), zero: "std::ptr::null_mut()".to_string() },
                    ],
                    checks: vec![format!("let {buffer} = unsafe {{ shim::text_out({buffer}, {capacity}, {length}) }}?;")],
                    // A borrowed result is passed as it is; an owned one is borrowed.
                    writes: vec![if compact.starts_with('&') {
                        format!("{buffer}.set(result)?;")
                    } else {
                        format!("{buffer}.set(&result)?;")
                    }],
                })
            }
            Shape::Enum(path) => {
                let (_, to) = self.enum_conversion(path, area)?;
                let (name, param) = out_param(ctype("i32", "int32_t"), used);
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set({to}(result));")],
                })
            }
            Shape::Class {
                by: ClassUse::Ref, ..
            } => {
                let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set(shim::handle(&result)?);")],
                })
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(
                **inner,
                Shape::Class {
                    by: ClassUse::Ref,
                    ..
                }
            ) =>
            {
                let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set(shim::handle(result)?);")],
                })
            }
            Shape::Struct(path) => {
                if let Ok((mirror, c_name)) = self.mirror(path, area) {
                    let (name, param) = out_param(
                        CType {
                            rust: mirror.clone(),
                            c: c_name,
                        },
                        used,
                    );
                    Ok(OutPlan {
                        params: vec![param],
                        checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                        writes: vec![format!("{name}.set({mirror}::from_rust(&result));")],
                    })
                } else {
                    let _ = self.opaque_clone(path, area)?;
                    let opaque = self.opaque_path(area);
                    let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                    let value = match self.shared_interface(path, area) {
                        Some(interface) => {
                            format!("{opaque}::insert_shared_as::<::{path}, dyn ::{interface}>(result, |value| value)")
                        }
                        None => format!("{opaque}::insert::<::{path}>(result)"),
                    };
                    Ok(OutPlan {
                        params: vec![param],
                        checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                        writes: vec![format!("{name}.set({value});")],
                    })
                }
            }
            Shape::DataEnum(path) => {
                let _ = self.opaque_clone(path, area)?;
                let opaque = self.opaque_path(area);
                let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set({opaque}::insert::<::{path}>(result));")],
                })
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Struct(_) | Shape::DataEnum(_)) => {
                let path = match &**inner {
                    Shape::Struct(path) | Shape::DataEnum(path) => path,
                    _ => unreachable!(),
                };
                if matches!(**inner, Shape::Struct(_)) {
                    if let Ok((mirror, c_name)) = self.mirror(path, area) {
                        let (name, param) = out_param(
                            CType {
                                rust: mirror.clone(),
                                c: c_name,
                            },
                            used,
                        );
                        return Ok(OutPlan {
                            params: vec![param],
                            checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                            writes: vec![format!("{name}.set({mirror}::from_rust(result));")],
                        });
                    }
                }
                let is_clone = self.opaque_clone(path, area)?;
                let opaque = self.opaque_path(area);
                let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                if is_static_ref(ty) {
                    return Ok(OutPlan {
                        params: vec![param],
                        checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                        writes: vec![format!(
                            "{name}.set({opaque}::insert_static::<::{path}>(result));"
                        )],
                    });
                }
                if !is_clone {
                    return Err(format!("borrowed &{path} result is not Clone"));
                }
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!(
                        "{name}.set({opaque}::insert_cloned::<::{path}>(result));"
                    )],
                })
            }
            Shape::Shared(inner) => match &**inner {
                Shape::Struct(path) | Shape::DataEnum(path) => {
                    let _ = self.opaque_clone(path, area)?;
                    let opaque = self.opaque_path(area);
                    let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                    let write = match parse_shared_ptr(ty) {
                        Some(SharedPtr::Rc) => {
                            format!("{name}.set({opaque}::insert_rc::<::{path}>(result));")
                        }
                        Some(SharedPtr::RefRc) => {
                            format!("{name}.set({opaque}::insert_rc::<::{path}>(result.clone()));")
                        }
                        Some(SharedPtr::Arc) => {
                            format!("{name}.set({opaque}::insert_arc::<::{path}>(result));")
                        }
                        Some(SharedPtr::RefArc) => {
                            format!("{name}.set({opaque}::insert_arc::<::{path}>(result.clone()));")
                        }
                        Some(SharedPtr::Box) => {
                            format!("{name}.set({opaque}::insert::<::{path}>(*result));")
                        }
                        None => return Err(format!("shared result `{ty}` is not in this wave")),
                    };
                    Ok(OutPlan {
                        params: vec![param],
                        checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                        writes: vec![write],
                    })
                }
                _ => Err(format!("shared result `{ty}` is not in this wave")),
            },
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Shared(_)) => {
                let Shape::Shared(target) = &**inner else {
                    unreachable!()
                };
                match &**target {
                    Shape::Struct(path) | Shape::DataEnum(path) => {
                        let _ = self.opaque_clone(path, area)?;
                        let opaque = self.opaque_path(area);
                        let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                        let write = match parse_shared_ptr(ty) {
                            Some(SharedPtr::RefRc) => {
                                format!("{name}.set({opaque}::insert_rc::<::{path}>(result.clone()));")
                            }
                            Some(SharedPtr::RefArc) => {
                                format!("{name}.set({opaque}::insert_arc::<::{path}>(result.clone()));")
                            }
                            _ => return Err(format!("borrowed shared result `{ty}` is not in this wave")),
                        };
                        Ok(OutPlan {
                            params: vec![param],
                            checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                            writes: vec![write],
                        })
                    }
                    _ => Err(format!("borrowed shared result `{ty}` is not in this wave")),
                }
            }
            Shape::Interface(path) => self.interface_output(ty, path, area, false, used),
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Interface(_)) => {
                let Shape::Interface(path) = &**inner else {
                    unreachable!()
                };
                self.interface_output(ty, path, area, false, used)
            }
            Shape::Tuple(items) if items.len() >= 2 && items.len() <= 4 => {
                let inner_tys = tuple_inners(ty)
                    .filter(|parts| parts.len() == items.len())
                    .ok_or_else(|| format!("tuple result `{ty}` could not be split"))?;
                let mut params = Vec::new();
                let mut checks = Vec::new();
                let mut writes = vec!["let tuple_result = result;".to_string()];
                for (index, (item_ty, item_shape)) in
                    inner_tys.iter().zip(items.iter()).enumerate()
                {
                    let sub = self.output(item_ty, item_shape, area, used)?;
                    params.extend(sub.params);
                    checks.extend(sub.checks);
                    writes.push(format!(
                        "{{ let result = tuple_result.{index}; {} }}",
                        sub.writes.join(" ")
                    ));
                }
                Ok(OutPlan {
                    params,
                    checks,
                    writes,
                })
            }
            Shape::Option(inner) => {
                let inner_ty = option_inner(ty);
                match &**inner {
                    Shape::Class {
                        by: ClassUse::Ref, ..
                    } => {
                        let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                        Ok(OutPlan {
                            params: vec![param],
                            checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                            writes: vec![format!(
                                "{name}.set(shim::optional_handle(result.as_ref())?);"
                            )],
                        })
                    }
                    Shape::Ref {
                        inner: class,
                        mutable: false,
                    } if matches!(
                        **class,
                        Shape::Class {
                            by: ClassUse::Ref,
                            ..
                        }
                    ) =>
                    {
                        let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                        Ok(OutPlan {
                            params: vec![param],
                            checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                            writes: vec![format!(
                                "{name}.set(shim::optional_handle(result)?);"
                            )],
                        })
                    }
                    Shape::Struct(path) if self.mirror(path, area).is_err() => {
                        let _ = self.opaque_clone(path, area)?;
                        let opaque = self.opaque_path(area);
                        let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                        Ok(OutPlan {
                            params: vec![param],
                            checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                            writes: vec![format!(
                                "{name}.set({opaque}::optional_insert::<::{path}>(result));"
                            )],
                        })
                    }
                    Shape::DataEnum(path) => {
                        let _ = self.opaque_clone(path, area)?;
                        let opaque = self.opaque_path(area);
                        let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                        Ok(OutPlan {
                            params: vec![param],
                            checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                            writes: vec![format!(
                                "{name}.set({opaque}::optional_insert::<::{path}>(result));"
                            )],
                        })
                    }
                    Shape::Ref {
                        inner: target,
                        mutable: false,
                    } if matches!(**target, Shape::Struct(_) | Shape::DataEnum(_)) => {
                        let path = match &**target {
                            Shape::Struct(path) | Shape::DataEnum(path) => path,
                            _ => unreachable!(),
                        };
                        if matches!(**target, Shape::Struct(_)) && self.mirror(path, area).is_ok() {
                            let plan = self.output(&inner_ty, target, area, used)?;
                            let present = out_name("present", used);
                            let mut params = plan.params;
                            params.push(CParam {
                                name: present.clone(),
                                ty: ctype("*mut bool", "bool*"),
                                zero: "std::ptr::null_mut()".to_string(),
                            });
                            let mut checks = plan.checks;
                            checks.push(format!(
                                "let {present} = unsafe {{ shim::out({present}) }}?;"
                            ));
                            let writes = vec![format!(
                                "match result {{ Some(result) => {{ {present}.set(true); {} }} None => {present}.set(false), }}",
                                plan.writes.join(" ")
                            )];
                            return Ok(OutPlan {
                                params,
                                checks,
                                writes,
                            });
                        }
                        let is_clone = self.opaque_clone(path, area)?;
                        let opaque = self.opaque_path(area);
                        let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                        if is_static_ref(&inner_ty) {
                            return Ok(OutPlan {
                                params: vec![param],
                                checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                                writes: vec![format!(
                                    "{name}.set({opaque}::optional_insert_static::<::{path}>(result));"
                                )],
                            });
                        }
                        if !is_clone {
                            return Err(format!("optional borrowed &{path} is not Clone"));
                        }
                        Ok(OutPlan {
                            params: vec![param],
                            checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                            writes: vec![format!(
                                "{name}.set({opaque}::optional_insert_cloned::<::{path}>(result));"
                            )],
                        })
                    }
                    Shape::Shared(target)
                        if matches!(**target, Shape::Struct(_) | Shape::DataEnum(_)) =>
                    {
                        let path = match &**target {
                            Shape::Struct(path) | Shape::DataEnum(path) => path,
                            _ => unreachable!(),
                        };
                        let _ = self.opaque_clone(path, area)?;
                        let opaque = self.opaque_path(area);
                        let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                        let write = match parse_shared_ptr(&inner_ty) {
                            Some(SharedPtr::Rc) => {
                                format!("{name}.set({opaque}::optional_insert_rc::<::{path}>(result));")
                            }
                            Some(SharedPtr::Arc) => {
                                format!("{name}.set({opaque}::optional_insert_arc::<::{path}>(result));")
                            }
                            _ => return Err(format!("an optional {inner_ty} is not in this wave")),
                        };
                        Ok(OutPlan {
                            params: vec![param],
                            checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                            writes: vec![write],
                        })
                    }
                    Shape::Interface(path) => {
                        self.interface_output(&inner_ty, path, area, true, used)
                    }
                    Shape::Ref {
                        inner: target,
                        mutable: false,
                    } if matches!(**target, Shape::Interface(_)) => {
                        let Shape::Interface(path) = &**target else {
                            unreachable!()
                        };
                        self.interface_output(&inner_ty, path, area, true, used)
                    }
                    shape if is_text(shape) || is_url(shape) => {
                        let mut plan = self.output(&inner_ty, shape, area, used)?;
                        let present = out_name("present", used);
                        plan.params.push(CParam {
                            name: present.clone(),
                            ty: ctype("*mut bool", "bool*"),
                            zero: "std::ptr::null_mut()".to_string(),
                        });
                        let buffer = plan.params[0].name.clone();
                        plan.checks.push(format!(
                            "let {present} = unsafe {{ shim::optional_out({present}) }};"
                        ));
                        // `Option<&str>` is passed as it is; an owned text is borrowed.
                        let text = if foreign(shape).is_some_and(crate::items::names_locale) {
                            "result.as_ref().map(|locale| locale.to_string()).as_deref()"
                        } else if is_url(shape) {
                            "result.as_ref().map(|url| url.as_str())"
                        } else if inner_ty.trim_start().starts_with('&') {
                            "result"
                        } else {
                            "result.as_deref()"
                        };
                        plan.writes = vec![format!("{buffer}.set_optional({text}, {present})?;")];
                        Ok(plan)
                    }
                    shape @ (Shape::Prim(_)
                    | Shape::Enum(_)
                    | Shape::Struct(_)
                    | Shape::Duration) => {
                        let plan = self.output(&inner_ty, shape, area, used)?;
                        let present = out_name("present", used);
                        let mut params = plan.params;
                        params.push(CParam {
                            name: present.clone(),
                            ty: ctype("*mut bool", "bool*"),
                            zero: "std::ptr::null_mut()".to_string(),
                        });
                        let mut checks = plan.checks;
                        checks.push(format!(
                            "let {present} = unsafe {{ shim::out({present}) }}?;"
                        ));
                        let writes = vec![format!(
                            "match result {{ Some(result) => {{ {present}.set(true); {} }} None => {present}.set(false), }}",
                            plan.writes.join(" ")
                        )];
                        Ok(OutPlan {
                            params,
                            checks,
                            writes,
                        })
                    }
                    other => Err(format!(
                        "an optional result of the shape {} is not in this wave",
                        other.text()
                    )),
                }
            }
            Shape::Future(_) => Err(
                "a future: an operation of the completion pattern of #2073 (`ferro_operation_*`), generated once that pattern is on main"
                    .to_string(),
            ),
            Shape::Vec(item) | Shape::Array(item, _) => self.sequence_output(ty, item, area, used),
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Slice(_) | Shape::Array(..)) => {
                let (Shape::Slice(item) | Shape::Array(item, _)) = &**inner else {
                    unreachable!()
                };
                self.sequence_output(ty, item, area, used)
            }
            other => Err(format!(
                "a result of the shape {} is not in this wave",
                other.text()
            )),
        }
    }

    /// How a failed `Result` of the error shape `error` becomes a status.
    fn error_conversion(&self, error: &Shape) -> Plan<&'static str> {
        match error {
            Shape::String | Shape::Str => Ok("shim::failed_display"),
            Shape::Ref { inner, .. } if matches!(**inner, Shape::Str) => Ok("shim::failed_display"),
            Shape::Opaque(path) if path == "url::ParseError" => Ok("shim::failed_display"),
            Shape::Struct(path) | Shape::Enum(path) | Shape::DataEnum(path) => {
                let &(krate, def) = self
                    .defs
                    .get(path)
                    .ok_or_else(|| format!("the error {path} is not found"))?;
                let implements = self.workspace.crates[krate].implements.get(&def);
                if implements
                    .is_some_and(|traits| traits.iter().any(|name| name.ends_with("Display")))
                {
                    return Ok("shim::failed_display");
                }
                let found = self.workspace.def(krate, def);
                let module = &self.workspace.crates[krate].code.modules[found.module];
                let debug = match module.items.get(found.item) {
                    Some(Item::Struct(item)) => derives(&item.attrs, "Debug"),
                    Some(Item::Enum(item)) => derives(&item.attrs, "Debug"),
                    _ => false,
                };
                if debug {
                    Ok("shim::failed_debug")
                } else {
                    Err(format!("the error {path} has no text"))
                }
            }
            other => Err(format!(
                "an error of the shape {} is not in this wave",
                other.text()
            )),
        }
    }
}

/// Whether a result is a sequence of items (through a `Result`).
fn returns_sequence(shape: &Shape) -> bool {
    match shape {
        Shape::Result(ok, _) => returns_sequence(ok),
        Shape::Vec(_) | Shape::Array(..) => true,
        Shape::Ref { inner, .. } => matches!(**inner, Shape::Slice(_) | Shape::Array(..)),
        _ => false,
    }
}

/// Whether a result is an `Rc<dyn ILockedFramebuffer>`, eligible for a zero-copy `_buffer` form
/// returning `(FerroHandle* lock, FerroBuffer* buffer)` (#2069, #2097).
fn returns_locked_framebuffer(ty: &str, shape: &Shape) -> bool {
    match shape {
        Shape::Result(ok, _) => {
            let ok_ty = ty
                .trim()
                .strip_prefix("Result<")
                .and_then(|rest| rest.rsplit_once(',').map(|(ok, _)| ok.trim()))
                .unwrap_or(ty);
            returns_locked_framebuffer(ok_ty, ok)
        }
        Shape::Interface(path) if path == "ferroui_base::platform::ILockedFramebuffer" => {
            matches!(parse_dyn_ptr(ty), Some((DynPtr::Rc, _)))
        }
        _ => false,
    }
}

/// Extracts the `Output = T` type from a `Future<Output = T>` type string, if written.
fn future_inner_ty(ty: &str) -> String {
    let Some(idx) = ty.find("Output") else {
        return String::new();
    };
    let rest = &ty[idx + "Output".len()..];
    let Some(eq) = rest.find('=') else {
        return String::new();
    };
    let after = rest[eq + 1..].trim();
    let mut depth = 0i32;
    let mut end = after.len();
    for (i, ch) in after.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => {
                if depth == 0 {
                    end = i;
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    after[..end].trim().to_string()
}

/// The path of a type of another crate, or of one a reference is of.
fn foreign(shape: &Shape) -> Option<&str> {
    match shape {
        Shape::Opaque(path) => Some(path),
        Shape::Ref { inner, mutable: false } => foreign(inner),
        _ => None,
    }
}

/// Whether a type crosses as its text: the `Url` of the `url` crate, or a `Locale`.
fn is_url(shape: &Shape) -> bool {
    foreign(shape).is_some_and(|path| crate::items::names_url(path) || crate::items::names_locale(path))
}

/// The text of a value of such a type.
fn text_of(shape: &Shape, value: &str) -> String {
    if foreign(shape).is_some_and(crate::items::names_locale) { format!("&{value}.to_string()") } else { format!("{value}.as_str()") }
}

/// Whether a type is the characters of a text as UTF-16.
fn is_characters(ty: &str, shape: &Shape) -> bool {
    foreign(shape).is_some_and(crate::items::names_memory) && ty.trim_end_matches('>').trim_end().ends_with("u16")
}

fn is_text(shape: &Shape) -> bool {
    match shape {
        Shape::String | Shape::Str => true,
        Shape::Ref {
            inner,
            mutable: false,
        } => matches!(**inner, Shape::Str | Shape::String),
        _ => false,
    }
}

/// The type inside `Option<...>` as written.
fn option_inner(ty: &str) -> String {
    let compact = ty.trim();
    compact
        .strip_prefix("Option<")
        .and_then(|rest| rest.strip_suffix('>'))
        .map(|inner| inner.trim().to_string())
        .unwrap_or_else(|| compact.to_string())
}

fn derives(attrs: &[syn::Attribute], name: &str) -> bool {
    attrs.iter().any(|attr| match &attr.meta {
        syn::Meta::List(list) if list.path.is_ident("derive") => list
            .tokens
            .to_string()
            .split(|ch: char| ch == ',' || ch.is_whitespace())
            .any(|word| word.ends_with(name)),
        _ => false,
    })
}

fn has_attribute(attrs: &[syn::Attribute], name: &str) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident(name))
}

fn has_cfg(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("cfg") {
            return false;
        }
        attr.meta.require_list().map_or(true, |list| !is_so_in_every_build(&crate::code::plain_text(&list.tokens)))
    })
}

/// A generated function.
#[derive(Clone)]
struct Shim {
    item: usize,
    c_name: String,
    params: Vec<CParam>,
    body: Vec<String>,
    doc: String,
    rust_path: String,
    is_unsafe: bool,
    /// Whether a test can expect a failure (a handle, the UI thread, or an out-parameter).
    fails_without_arguments: bool,
    /// Which form (`Default`, `View`, or `Buffer`) this shim represents.
    form: PlanForm,
    /// The thread rule the header states.
    thread: &'static str,
}

/// Generates the areas: their files, and the status `generated` of what they cover.
pub fn generate(
    workspace: &Workspace,
    items: &mut [Vec<(i64, ApiItem)>],
    values: &HashSet<String>,
    hand_written: &HashSet<String>,
    events: &[(String, String, String, String)],
    event_ids: &HashMap<String, i64>,
) -> Generated {
    let mut defs = HashMap::new();
    for (krate, api) in workspace.crates.iter().enumerate() {
        for (index, def) in api.defs.iter().enumerate() {
            if def.is_public() {
                defs.entry(def.path().to_string()).or_insert((krate, index));
            }
        }
    }
    let mut types = collect_types(workspace, values, hand_written);
    types.any_thread = values_of_no_thread(workspace, items, &types);
    (types.by_value, types.access) = by_value_structs(workspace, items, &types, hand_written);
    // The argument types of the routed events of the areas.
    let mut event_args = HashSet::new();
    for (_, _, _, args) in events {
        let found: Vec<&String> = defs
            .iter()
            .filter(|(path, &(krate, def))| {
                path.rsplit("::").next() == Some(args.as_str())
                    && workspace.def(krate, def).kind == DefKind::Struct
                    && AREAS
                        .iter()
                        .any(|area| path.starts_with(&format!("{}::", area.krate)))
            })
            .map(|(path, _)| path)
            .collect();
        if let [path] = found.as_slice() {
            event_args.insert((*path).clone());
        }
    }
    let mut class_short_names: HashSet<(String, &'static str)> = HashSet::new();
    for area in AREAS {
        if !matches!(area.name, "base" | "controls") {
            continue;
        }
        let Some(krate) = workspace.crate_index(area.krate) else {
            continue;
        };
        for def in &workspace.crates[krate].defs {
            if def.is_public() && def.kind == DefKind::Class {
                class_short_names.insert((snake(&def.name), area.name));
            }
        }
    }
    let generator = Generator {
        workspace,
        defs,
        types,
        hand_written,
        plan_form: std::cell::Cell::new(PlanForm::Default),
        event_args,
        class_short_names,
    };
    let small = generator.types.by_value.keys().map(|path| (path.clone(), generator.types.access.get(path).cloned()));
    let mut generated = Generated { by_value: small.collect(), ..Generated::default() };
    let mut used_names: HashSet<String> = hand_written.clone();
    for area in AREAS {
        let Some(krate) = workspace.crate_index(area.krate) else {
            continue;
        };
        let mut shims = Vec::new();
        let mut not_generated = Vec::new();
        for (position, (_, item)) in items[krate].iter().enumerate() {
            if item.status != Status::Exportable {
                continue;
            }
            if item.deprecated {
                not_generated.push((position, "deprecated item".to_string()));
                continue;
            }
            if !is_always_enabled_capi_cfg(&item.cfg) {
                not_generated.push((position, format!("behind #[cfg({})]", item.cfg.join(", "))));
                continue;
            }
            if matches!(item.kind, "const" | "assoc_const") {
                if area.name == "base" {
                    generator.plan_form.set(PlanForm::Default);
                }
                // A sequence that has no view has the form with the buffer of the caller.
                let planned = generator.plan_const(item, position, area, &mut used_names).or_else(|_| {
                    generator.plan_form.set(PlanForm::Default);
                    generator.plan_const(item, position, area, &mut used_names)
                });
                match planned {
                    Ok(shim) => {
                        shims.push(shim);
                        // A small struct by value too.
                        if matches!(&item.const_type, Some((_, Shape::Struct(path))) if generator.types.by_value.contains_key(path)) {
                            let before = generator.plan_form.replace(PlanForm::Value);
                            let by_value = generator.plan_const(item, position, area, &mut used_names);
                            generator.plan_form.set(before);
                            shims.extend(by_value);
                        }
                    }
                    Err(why) => not_generated.push((position, why)),
                }
                continue;
            }
            if !matches!(
                item.kind,
                "method" | "constructor" | "static_method" | "function" | "trait_method"
            ) {
                continue;
            }
            match generator.plan(item, position, area, &mut used_names, PlanForm::Default) {
                Ok(shim) => {
                    shims.push(shim);
                    // A locked framebuffer result has a zero-copy `_buffer` form (`FerroBuffer`, #2069, #2097).
                    if let Ok(buffer) =
                        generator.plan(item, position, area, &mut used_names, PlanForm::Buffer)
                    {
                        shims.push(buffer);
                    }
                    // A sequence out has a view form too, with no copy of an owned result.
                    if let Ok(view) =
                        generator.plan(item, position, area, &mut used_names, PlanForm::View)
                    {
                        shims.push(view);
                    }
                    // Small structs cross by value too. The constants after it keep the form they
                    // had before there was this one.
                    let before = generator.plan_form.get();
                    if let Ok(by_value) =
                        generator.plan(item, position, area, &mut used_names, PlanForm::Value)
                    {
                        shims.push(by_value);
                    }
                    generator.plan_form.set(before);
                }
                Err(why) => not_generated.push((position, why)),
            }
        }
        // Why an exportable item of the area has no function yet: what the coverage waves do.
        for (position, why) in not_generated {
            items[krate][position].1.reason = format!("not generated yet: {why}");
        }
        // Backward-compatibility aliases after unifying `ferroui_controls::platform::{IPlatformHandle, PlatformHandle}`
        // with `ferroui_base::platform` (Track 7 / #1775).
        if area.name == "controls" {
            for shim in controls_platform_handle_compat_shims(&mut used_names) {
                shims.push(shim);
            }
        }
        // The typed subscriptions of the routed events of the classes of the area.
        for (event_crate, owner, name, _) in events {
            if event_crate != area.krate {
                continue;
            }
            let Some(&id) = event_ids.get(name) else {
                continue;
            };
            let owner_path = generator
                .defs
                .iter()
                .find_map(|(path, &(krate_index, def))| {
                    let found = workspace.def(krate_index, def);
                    (found.kind == DefKind::Class
                        && found.name == *owner
                        && workspace.crates[krate_index].info.ident == area.krate)
                        .then(|| path.clone())
                });
            let Some(owner_path) = owner_path else {
                continue;
            };
            let c_name = format!("ferro_{}_subscribe_{}", snake(owner), snake(name));
            if used_names.contains(&c_name) {
                continue;
            }
            used_names.insert(c_name.clone());
            shims.push(subscription_shim(c_name, &owner_path, owner, name, id));
        }
        let compat = compat_alias_shims(area.name, &shims, &mut used_names);
        shims.extend(compat);
        for shim in &shims {
            if shim.item == usize::MAX {
                generated.functions.push((
                    area.name.to_string(),
                    shim.c_name.clone(),
                    shim.rust_path.clone(),
                ));
                continue;
            }
            let (_, item) = &mut items[krate][shim.item];
            item.status = Status::Generated;
            item.reason = String::new();
            item.detail.set(
                match shim.form {
                    PlanForm::Default => "c_function",
                    PlanForm::View => "c_view",
                    PlanForm::Buffer => "c_buffer",
                    PlanForm::Value => "c_by_value",
                },
                shim.c_name.as_str(),
            );
            item.detail.set("area", area.name);
            generated.functions.push((
                area.name.to_string(),
                shim.c_name.clone(),
                item.path.clone(),
            ));
        }
        for (path, (owner, name)) in generator.types.structs.iter().chain(&generator.types.by_value) {
            if owner == area.name {
                generated
                    .structs
                    .push((area.name.to_string(), name.clone(), path.clone()));
            }
        }
        for (path, (owner, _, _)) in &generator.types.enums {
            if owner == area.name {
                generated.enums.push((area.name.to_string(), path.clone()));
            }
        }
        // The value structs and enumerations of the area are generated too.
        for (_, item) in items[krate].iter_mut() {
            let mirror = generator
                .types
                .structs
                .get(&item.path)
                .filter(|(owner, _)| owner == area.name)
                .map(|(_, name)| name.clone());
            if let Some(name) = mirror {
                item.status = Status::Generated;
                item.reason = String::new();
                item.detail.set("c_struct", name.as_str());
                item.detail.set("area", area.name);
            }
            if let Some((_, name)) = generator
                .types
                .by_value
                .get(&item.path)
                .filter(|(owner, _)| owner == area.name)
            {
                item.detail.set("c_value_struct", name.as_str());
            }
            let constants = generator
                .types
                .enums
                .get(&item.path)
                .filter(|(owner, _, _)| owner == area.name)
                .map(|(_, _, prefix)| prefix.clone());
            if let Some(prefix) = constants {
                item.status = Status::Generated;
                item.reason = String::new();
                item.detail.set("c_constants", format!("{prefix}_*"));
                item.detail.set("area", area.name);
            }
            if generator
                .types
                .opaques
                .get(&item.path)
                .is_some_and(|(owner, _)| owner == area.name || (area.krate == "ferroui_system" && owner == "system"))
            {
                item.status = Status::Generated;
                item.reason = String::new();
                item.detail.set("c_handle", "opaque");
                item.detail.set("area", area.name);
            }
            if generator
                .types
                .interfaces
                .get(&item.path)
                .is_some_and(|owner| owner == area.name || (area.krate == "ferroui_system" && owner == "system"))
            {
                item.status = Status::Generated;
                item.reason = String::new();
                item.detail.set("c_handle", "interface");
                item.detail.set("area", area.name);
            }
            if item.kind == "class" && item.status == Status::Exportable {
                item.status = Status::Generated;
                item.reason = String::new();
                item.detail.set("c_handle", "object");
                item.detail.set("area", area.name);
            }
        }
        generated.files.extend(generator.area_files(area, &shims));
    }
    generated
}

/// ABI-1 compatibility forwarding shims for LiveCharts types renamed in #1338
/// (`Chart` -> `LiveChart`, `Axis` -> `LiveAxis`, `AreaSeries` -> `LiveAreaSeries`,
/// `LineSeries` -> `LiveLineSeries`, `DateTimeAxis` -> `LiveDateTimeAxis`,
/// `ChartSeriesCollection` -> `LiveChartSeriesCollection`).
fn compat_alias_shims(
    area_name: &str,
    shims: &[Shim],
    used_names: &mut HashSet<String>,
) -> Vec<Shim> {
    if area_name != "livecharts" {
        return Vec::new();
    }
    const SPECIAL: &[(&str, &str)] = &[
        ("ferro_live_chart_new", "ferro_livecharts_chart_new"),
        ("ferro_live_chart_revision", "ferro_livecharts_chart_revision"),
        ("ferro_live_axis_new", "ferro_livecharts_axis_new"),
        ("ferro_live_area_series_new", "ferro_livecharts_area_series_new"),
        ("ferro_live_line_series_new", "ferro_livecharts_line_series_new"),
        ("ferro_live_date_time_axis_new", "ferro_livecharts_date_time_axis_new"),
    ];
    const PREFIXES: &[(&str, &str)] = &[
        ("ferro_live_chart_series_collection_", "ferro_chart_series_collection_"),
        ("ferro_live_chart_", "ferro_chart_"),
        ("ferro_live_axis_", "ferro_axis_"),
        ("ferro_live_area_series_", "ferro_area_series_"),
        ("ferro_live_line_series_", "ferro_line_series_"),
        ("ferro_live_date_time_axis_", "ferro_date_time_axis_"),
    ];
    let mut out = Vec::new();
    for shim in shims {
        let alias = SPECIAL
            .iter()
            .find_map(|&(new_name, old_name)| {
                (shim.c_name == new_name).then(|| old_name.to_string())
            })
            .or_else(|| {
                PREFIXES.iter().find_map(|&(new_prefix, old_prefix)| {
                    shim.c_name
                        .strip_prefix(new_prefix)
                        .map(|rest| format!("{old_prefix}{rest}"))
                })
            });
        let Some(alias) = alias else {
            continue;
        };
        if !used_names.insert(alias.clone()) {
            continue;
        }
        let mut cloned = shim.clone();
        cloned.item = usize::MAX;
        cloned.c_name = alias;
        out.push(cloned);
    }
    out
}

/// The typed subscription of a routed event: `ferro_subscribe_data` with the ID of the event,
/// with no name looked up (#2098).
fn subscription_shim(c_name: String, owner_path: &str, owner: &str, name: &str, id: i64) -> Shim {
    let body = vec![
        "let subscription = match unsafe { shim::out(subscription) } {".to_string(),
        "            Ok(out) => out,".to_string(),
        "            Err(fault) => {".to_string(),
        "                if let Some(release) = release {".to_string(),
        "                    unsafe { release(user_data) };".to_string(),
        "                }".to_string(),
        "                return Err(fault);".to_string(),
        "            }".to_string(),
        "        };".to_string(),
        format!("let token = ::ferroui_capi::ferro_subscribe_data(object, {id}, function, user_data, release);"),
        "if token < 0 {".to_string(),
        "            return Err(shim::reported(token));".to_string(),
        "        }".to_string(),
        "subscription.set(token);".to_string(),
    ];
    Shim {
        item: usize::MAX,
        c_name,
        params: vec![
            CParam { name: "object".to_string(), ty: ctype("FerroHandle", "FerroHandle"), zero: "0".to_string() },
            CParam { name: "function".to_string(), ty: ctype("shim::FerroEventDataFn", "FerroEventDataFn"), zero: "None".to_string() },
            CParam { name: "user_data".to_string(), ty: ctype("*mut std::ffi::c_void", "void*"), zero: "std::ptr::null_mut()".to_string() },
            CParam { name: "release".to_string(), ty: ctype("shim::FerroReleaseFn", "FerroReleaseFn"), zero: "None".to_string() },
            CParam { name: "subscription".to_string(), ty: ctype("*mut i64", "int64_t*"), zero: "std::ptr::null_mut()".to_string() },
        ],
        body,
        doc: format!(
            "Subscribes `function` to the routed event `{name}` of a `{owner}` (event ID {id}, no name is looked up): it is called on the UI thread with `user_data`, the sender (borrowed for the call) and 0, and a result of 1 marks the event handled. `release` (may be NULL) is called with `user_data` when the subscription ends (`ferro_unsubscribe` with the subscription written to `subscription`, or the object goes away), and at once when the call fails."
        ),
        rust_path: format!("{owner_path}::{}_event", snake(name)),
        is_unsafe: true,
        fails_without_arguments: true,
        form: PlanForm::Default,
        thread: "UI thread only.",
    }
}

/// The features that every build of the C ABI has on in the crates it calls: what is behind one of them is there. `app-builder` and
/// `controls` are defaults of the framework, `previewer` and `previewer-platform` those of the designer support.
const FEATURES_OF_EVERY_BUILD: [&str; 4] = ["app-builder", "controls", "previewer", "previewer-platform"];

/// Whether a condition of a `#[cfg(...)]` is so in every build of the C ABI.
fn is_so_in_every_build(condition: &str) -> bool {
    let feature = condition.trim().strip_prefix("feature = \"").and_then(|rest| rest.strip_suffix('"'));
    feature.is_some_and(|feature| FEATURES_OF_EVERY_BUILD.contains(&feature))
}

/// Whether an item is there in every build of the C ABI.
fn is_always_enabled_capi_cfg(cfg: &[String]) -> bool {
    cfg.iter().all(|condition| is_so_in_every_build(condition))
}

/// Backward-compatibility C ABI aliases for the 4 functions previously emitted on the duplicate
/// `ferroui_controls::platform::{IPlatformHandle, PlatformHandle}` definitions prior to their
/// unification with `ferroui_base::platform` (Track 7 / #1775).
fn controls_platform_handle_compat_shims(used_names: &mut HashSet<String>) -> Vec<Shim> {
    let mut out = Vec::new();
    let specs: Vec<(&str, &str, &str, Vec<CParam>, Vec<&str>, bool, &str)> = vec![
        (
            "ferro_controls_i_platform_handle_handle",
            "ferroui_controls::platform::IPlatformHandle::handle",
            "Calls `ferroui_controls::platform::IPlatformHandle::handle`. Returns FERRO_OK, or a negative status with the message in `ferro_last_error`. UI thread only.",
            vec![
                CParam { name: "this".into(), ty: ctype("FerroHandle", "FerroHandle"), zero: "0".into() },
                CParam { name: "out".into(), ty: ctype("*mut i64", "int64_t*"), zero: "std::ptr::null_mut()".into() },
            ],
            vec![
                "let out = unsafe { shim::out(out) }?;",
                "shim::ui()?;",
                "::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_controls::platform::IPlatformHandle, _>(this, |receiver| {",
                "    let result = ::ferroui_controls::platform::IPlatformHandle::handle(receiver);",
                "    out.set(result as i64);",
                "    Ok(())",
                "})?;",
            ],
            true,
            "UI thread only.",
        ),
        (
            "ferro_controls_i_platform_handle_handle_descriptor",
            "ferroui_controls::platform::IPlatformHandle::handle_descriptor",
            "Calls `ferroui_controls::platform::IPlatformHandle::handle_descriptor`. Returns FERRO_OK, or a negative status with the message in `ferro_last_error`. UI thread only.",
            vec![
                CParam { name: "this".into(), ty: ctype("FerroHandle", "FerroHandle"), zero: "0".into() },
                CParam { name: "buffer".into(), ty: ctype("*mut c_char", "char*"), zero: "std::ptr::null_mut()".into() },
                CParam { name: "capacity".into(), ty: ctype("i64", "int64_t"), zero: "0".into() },
                CParam { name: "length".into(), ty: ctype("*mut i64", "int64_t*"), zero: "std::ptr::null_mut()".into() },
                CParam { name: "present".into(), ty: ctype("*mut bool", "bool*"), zero: "std::ptr::null_mut()".into() },
            ],
            vec![
                "let buffer = unsafe { shim::text_out(buffer, capacity, length) }?;",
                "let present = unsafe { shim::optional_out(present) };",
                "shim::ui()?;",
                "::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_controls::platform::IPlatformHandle, _>(this, |receiver| {",
                "    let result = ::ferroui_controls::platform::IPlatformHandle::handle_descriptor(receiver);",
                "    buffer.set_optional(result, present)?;",
                "    Ok(())",
                "})?;",
            ],
            true,
            "UI thread only.",
        ),
        (
            "ferro_controls_i_platform_handle_equals",
            "ferroui_controls::platform::IPlatformHandle::equals",
            "Calls `ferroui_controls::platform::IPlatformHandle::equals`. Returns FERRO_OK, or a negative status with the message in `ferro_last_error`. UI thread only.",
            vec![
                CParam { name: "this".into(), ty: ctype("FerroHandle", "FerroHandle"), zero: "0".into() },
                CParam { name: "other".into(), ty: ctype("FerroHandle", "FerroHandle"), zero: "0".into() },
                CParam { name: "out".into(), ty: ctype("*mut bool", "bool*"), zero: "std::ptr::null_mut()".into() },
            ],
            vec![
                "let out = unsafe { shim::out(out) }?;",
                "shim::ui()?;",
                "::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_controls::platform::IPlatformHandle, _>(this, |receiver| {",
                "    ::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_controls::platform::IPlatformHandle, _>(other, |other| {",
                "        let result = ::ferroui_controls::platform::IPlatformHandle::equals(receiver, other);",
                "        out.set(result);",
                "        Ok(())",
                "    })?;",
                "    Ok(())",
                "})?;",
            ],
            true,
            "UI thread only.",
        ),
        (
            "ferro_controls_platform_handle_new",
            "ferroui_controls::platform::PlatformHandle::new",
            "Calls `ferroui_controls::platform::PlatformHandle::new`. Returns FERRO_OK, or a negative status with the message in `ferro_last_error`. Any thread.",
            vec![
                CParam { name: "handle".into(), ty: ctype("i64", "int64_t"), zero: "0".into() },
                CParam { name: "has_descriptor".into(), ty: ctype("bool", "bool"), zero: "false".into() },
                CParam { name: "descriptor".into(), ty: ctype("*const c_char", "const char*"), zero: "std::ptr::null()".into() },
                CParam { name: "descriptor_length".into(), ty: ctype("i64", "int64_t"), zero: "0".into() },
                CParam { name: "out".into(), ty: ctype("*mut FerroHandle", "FerroHandle*"), zero: "std::ptr::null_mut()".into() },
            ],
            vec![
                "let out = unsafe { shim::out(out) }?;",
                "let descriptor = if has_descriptor { Some(unsafe { shim::text(descriptor, descriptor_length) }?) } else { None };",
                "let result = ::ferroui_controls::platform::PlatformHandle::new(shim::signed_index(handle)?, descriptor);",
                "out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::platform::PlatformHandle>(result));",
            ],
            true,
            "Any thread.",
        ),
    ];
    for (c_name, rust_path, doc, params, body, fails, thread) in specs {
        if used_names.insert(c_name.to_string()) {
            out.push(Shim {
                item: usize::MAX,
                c_name: c_name.to_string(),
                params,
                body: body.into_iter().map(String::from).collect(),
                doc: doc.to_string(),
                rust_path: rust_path.to_string(),
                is_unsafe: true,
                fails_without_arguments: fails,
                form: PlanForm::Default,
                thread,
            });
        }
    }
    out
}

/// The value structs and unit enumerations of the areas that have a C form.
fn collect_types(
    workspace: &Workspace,
    values: &HashSet<String>,
    hand_written: &HashSet<String>,
) -> Types {
    let mut structs = BTreeMap::new();
    let mut enums = BTreeMap::new();
    for area in AREAS {
        let mut crate_indices = Vec::new();
        if let Some(krate) = workspace.crate_index(area.krate) {
            crate_indices.push(krate);
        }
        if area.krate == "ferroui_base" {
            for sub in [
                "ferroui_geometry",
                "ferroui_platform_core",
                "ferroui_graphics_contracts",
                "ferroui_rendering_contracts",
                "ferroui_windowing_contracts",
                "ferroui_compositor",
            ] {
                if let Some(idx) = workspace.crate_index(sub) {
                    crate_indices.push(idx);
                }
            }
        } else if area.krate == "ferroui_controls" {
            for sub in [
                "ferroui_accessibility_contracts",
                "ferroui_windowing_contracts",
            ] {
                if let Some(idx) = workspace.crate_index(sub) {
                    crate_indices.push(idx);
                }
            }
        }
        if crate_indices.is_empty() {
            continue;
        }
        let mut struct_names: HashMap<String, usize> = HashMap::new();
        let mut enum_names: HashMap<String, usize> = HashMap::new();
        let mut candidates_structs = Vec::new();
        let mut candidates_enums = Vec::new();
        let expected_prefix = format!("{}::", area.krate);
        for &krate in &crate_indices {
            let api = &workspace.crates[krate];
            let is_extracted = api.info.ident != area.krate;
            for (index, def) in api.defs.iter().enumerate() {
                if !def.is_public()
                    || !is_always_enabled_capi_cfg(&api.code.modules[def.module].cfg)
                    || !is_always_enabled_capi_cfg(&def.path_cfg)
                    || (is_extracted && !def.path().starts_with(&expected_prefix))
                {
                    continue;
                }
                let item = api.code.modules[def.module].items.get(def.item);
                match (def.kind, item) {
                    (DefKind::Struct, Some(Item::Struct(declared)))
                        if values.contains(def.path())
                            && !has_attribute(&declared.attrs, "non_exhaustive")
                            && !has_cfg(&declared.attrs)
                            && !has_attribute(&declared.attrs, "deprecated")
                            && declared.fields.iter().all(|field| !has_cfg(&field.attrs)) =>
                    {
                        *struct_names.entry(def.name.clone()).or_default() += 1;
                        candidates_structs.push((krate, index));
                    }
                    (DefKind::Enum, Some(Item::Enum(declared)))
                        if workspace.unit_only(krate, index)
                            && !has_cfg(&declared.attrs)
                            && !has_attribute(&declared.attrs, "deprecated")
                            && declared.variants.iter().all(|variant| {
                                !has_cfg(&variant.attrs) && !has_attribute(&variant.attrs, "deprecated")
                            })
                            && enum_values(declared).is_some() =>
                    {
                        *enum_names.entry(def.name.clone()).or_default() += 1;
                        candidates_enums.push((krate, index));
                    }
                    _ => {}
                }
            }
        }
        let type_pascal = |name: &str| {
            if name.contains('_') || name.starts_with(|ch: char| ch.is_ascii_lowercase()) {
                pascal(name)
            } else {
                name.to_string()
            }
        };
        let qualified = |krate: usize, index: usize| -> String {
            let api = &workspace.crates[krate];
            let def = &api.defs[index];
            let module = &api.code.modules[def.module].path;
            module
                .iter()
                .map(|part| pascal(part))
                .chain([type_pascal(&def.name)])
                .collect()
        };
        for (krate, index) in candidates_structs {
            let def = &workspace.crates[krate].defs[index];
            let base = if struct_names[&def.name] > 1 {
                qualified(krate, index)
            } else {
                type_pascal(&def.name)
            };
            let name = format!("Ferro{}{}", pascal(area.name), base);
            if !hand_written.contains(&name) {
                structs.insert(def.path().to_string(), (area.name.to_string(), name));
            }
        }
        for (krate, index) in candidates_enums {
            let def = &workspace.crates[krate].defs[index];
            let base = if enum_names[&def.name] > 1 {
                qualified(krate, index)
            } else {
                type_pascal(&def.name)
            };
            let prefix = format!(
                "FERRO_{}_{}",
                area_c_name(area.name).to_uppercase(),
                snake(&base).to_uppercase()
            );
            enums.insert(
                def.path().to_string(),
                (area.name.to_string(), snake(&base), prefix),
            );
        }
    }
    // A struct whose fields have no C form yet (an enumeration without constants, a struct of
    // another crate not reachable by `uses`) is left out, and so are the structs that hold it.
    loop {
        let before = structs.len();
        let known = structs.clone();
        structs.retain(|path, (owner, _)| {
            struct_fields(workspace, path).is_some_and(|fields| {
                fields
                    .iter()
                    .all(|(_, shape)| field_supported(shape, owner, &known, &enums))
            })
        });
        if structs.len() == before {
            break;
        }
    }
    // Concrete non-generic opaque structs, data enums, and traits across the areas + ferroui_system (#2099).
    let mut opaques = BTreeMap::new();
    let mut interfaces = BTreeMap::new();
    let mut trait_supers: HashMap<String, Vec<String>> = HashMap::new();
    let type_sources: Vec<(&str, &str)> = AREAS
        .iter()
        .map(|area| (area.krate, area.name))
        .chain([
            ("ferroui_geometry", "base"),
            ("ferroui_platform_core", "base"),
            ("ferroui_graphics_contracts", "base"),
            ("ferroui_rendering_contracts", "base"),
            ("ferroui_compositor", "base"),
            ("ferroui_accessibility_contracts", "controls"),
            ("ferroui_windowing_contracts", ""),
            ("ferroui_system", "system"),
        ])
        .collect();
    for (krate_ident, default_owner) in type_sources {
        let Some(krate) = workspace.crate_index(krate_ident) else {
            continue;
        };
        let is_contract_crate = matches!(
            krate_ident,
            "ferroui_geometry"
                | "ferroui_platform_core"
                | "ferroui_graphics_contracts"
                | "ferroui_rendering_contracts"
                | "ferroui_compositor"
                | "ferroui_accessibility_contracts"
                | "ferroui_windowing_contracts"
        );
        let api = &workspace.crates[krate];
        for (index, def) in api.defs.iter().enumerate() {
            if !def.is_public()
                || !is_always_enabled_capi_cfg(&api.code.modules[def.module].cfg)
                || !is_always_enabled_capi_cfg(&def.path_cfg)
                || workspace.has_any_generics(krate, index)
            {
                continue;
            }
            let owner = if is_contract_crate {
                if def.path().starts_with("ferroui_base::") {
                    "base"
                } else if def.path().starts_with("ferroui_controls::") {
                    "controls"
                } else {
                    continue;
                }
            } else {
                default_owner
            };
            let item = api.code.modules[def.module].items.get(def.item);
            match (def.kind, item) {
                (DefKind::Struct, Some(Item::Struct(declared)))
                    if !structs.contains_key(def.path())
                        && !has_cfg(&declared.attrs)
                        && !has_attribute(&declared.attrs, "deprecated") =>
                {
                    opaques.insert(
                        def.path().to_string(),
                        (owner.to_string(), derives(&declared.attrs, "Clone")),
                    );
                }
                (DefKind::Enum, Some(Item::Enum(declared)))
                    if !workspace.unit_only(krate, index)
                        && !has_cfg(&declared.attrs)
                        && !has_attribute(&declared.attrs, "deprecated") =>
                {
                    opaques.insert(
                        def.path().to_string(),
                        (owner.to_string(), derives(&declared.attrs, "Clone")),
                    );
                }
                (DefKind::Trait, Some(Item::Trait(declared)))
                    if !has_cfg(&declared.attrs)
                        && !has_attribute(&declared.attrs, "deprecated")
                        && is_dyn_compatible(declared) =>
                {
                    let mut supers = Vec::new();
                    for bound in &declared.supertraits {
                        if let syn::TypeParamBound::Trait(trait_bound) = bound {
                            if let Some(crate::api::Target::Def(sk, sd)) =
                                workspace.resolve_type_path(krate, def.module, &trait_bound.path)
                            {
                                if workspace.def(sk, sd).kind == DefKind::Trait {
                                    supers.push(workspace.def(sk, sd).path().to_string());
                                }
                            }
                        }
                    }
                    trait_supers.insert(def.path().to_string(), supers);
                    interfaces.insert(def.path().to_string(), owner.to_string());
                }
                _ => {}
            }
        }
    }
    // Drop any trait that inherits from a non-dyn-compatible workspace trait (e.g. `ObjectType`).
    loop {
        let before = interfaces.len();
        let known = interfaces.clone();
        interfaces.retain(|path, _| {
            trait_supers
                .get(path)
                .is_none_or(|supers| supers.iter().all(|s| known.contains_key(s)))
        });
        if interfaces.len() == before {
            break;
        }
    }
    Types {
        structs,
        by_value: BTreeMap::new(),
        access: HashMap::new(),
        enums,
        opaques,
        any_thread: BTreeSet::new(),
        interfaces,
    }
}

/// Whether every field of the struct is public.
fn has_public_fields(workspace: &Workspace, path: &str) -> bool {
    workspace.crates.iter().any(|api| {
        api.defs.iter().any(|def| {
            def.path() == path
                && matches!(
                    api.code.modules[def.module].items.get(def.item),
                    Some(Item::Struct(declared))
                        if declared.fields.iter().all(|field| matches!(field.vis, syn::Visibility::Public(_)))
                )
        })
    })
}

impl Types {
    /// The lines of a function with the values that belong to no thread in the table of the process.
    fn in_table(&self, body: Vec<String>) -> Vec<String> {
        const FUNCTIONS: [&str; 8] = [
            "insert", "optional_insert", "insert_cloned", "optional_insert_cloned", "insert_rc",
            "optional_insert_rc", "get_rc", "optional_get_rc",
        ];
        let name = |line: &str, at: usize| {
            let start = line[..at].rfind("::").map_or(0, |end| end + 2);
            let end = line[at + 5..].find('>').map(|end| at + 5 + end)?;
            (FUNCTIONS.contains(&&line[start..at]) && self.any_thread.contains(&line[at + 5..end])).then_some(at)
        };
        body.into_iter()
            .map(|mut line| {
                let places: Vec<usize> = line.match_indices("::<::").filter_map(|(at, _)| name(&line, at)).collect();
                for at in places.into_iter().rev() {
                    line.insert_str(at, "_value");
                }
                line
            })
            .collect()
    }
}

/// The types of the workspace by their name, with the crate each is in.
type Declared<'a> = HashMap<&'a str, Vec<(usize, &'a Item)>>;

/// The opaque types whose values belong to no thread: they can be copied, no method changes them,
/// and their fields are plain data down to the last. The table they are put in takes `Send + Sync`
/// values only, so a wrong one does not compile.
fn values_of_no_thread(workspace: &Workspace, items: &[Vec<(i64, ApiItem)>], types: &Types) -> BTreeSet<String> {
    let mut declared = Declared::new();
    let mut by_path = Vec::new();
    for (krate, api) in workspace.crates.iter().enumerate() {
        for def in &api.defs {
            if let Some(item @ (Item::Struct(_) | Item::Enum(_))) = api.code.modules[def.module].items.get(def.item) {
                declared.entry(def.name.as_str()).or_default().push((krate, item));
                by_path.push((def.path(), (krate, item)));
            }
        }
    }
    let base_family: HashSet<usize> = [
        "ferroui_base",
        "ferroui_geometry",
        "ferroui_platform_core",
        "ferroui_graphics_contracts",
        "ferroui_rendering_contracts",
        "ferroui_windowing_contracts",
        "ferroui_accessibility_contracts",
        "ferroui_compositor",
        "ferroui_controls",
    ]
    .into_iter()
    .filter_map(|ident| workspace.crate_index(ident))
    .collect();
    let changed: HashSet<&str> = items
        .iter()
        .flatten()
        .filter(|(_, item)| item.signature.as_ref().is_some_and(|signature| signature.receiver == Receiver::Exclusive))
        .filter_map(|(_, item)| item.parent.as_deref())
        .collect();
    by_path
        .into_iter()
        .filter(|(path, item)| {
            types.opaques.get(*path).is_some_and(|(_, is_clone)| *is_clone)
                && !changed.contains(path)
                && is_plain_data(*item, &declared, &base_family, &mut Vec::new())
        })
        .map(|(path, _)| path.to_string())
        .collect()
}

/// Whether a type holds numbers, text, lists of them and other such types only.
fn is_plain_data<'a>(
    (krate, item): (usize, &'a Item),
    declared: &Declared<'a>,
    base_family: &HashSet<usize>,
    above: &mut Vec<&'a Item>,
) -> bool {
    // `ValueRc` is `Arc` in every build that has the C ABI (the feature `values-on-any-thread` of `ferroui-base`).
    const PLAIN: [&str; 27] = [
        "Arc", "ValueRc", "Box", "Option", "String", "Vec", "Url", "Duration", "bool", "char", "str", "f32", "f64", "i8",
        "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "std", "url",
    ];
    fn is_plain<'a>(
        ty: &syn::Type,
        krate: usize,
        declared: &Declared<'a>,
        base_family: &HashSet<usize>,
        above: &mut Vec<&'a Item>,
    ) -> bool {
        match ty {
            syn::Type::Array(array) => is_plain(&array.elem, krate, declared, base_family, above),
            syn::Type::Slice(slice) => is_plain(&slice.elem, krate, declared, base_family, above),
            syn::Type::Tuple(tuple) => tuple.elems.iter().all(|one| is_plain(one, krate, declared, base_family, above)),
            syn::Type::Path(path) if path.qself.is_none() => {
                let Some(last) = path.path.segments.last() else {
                    return false;
                };
                let name = last.ident.to_string();
                let inner = match &last.arguments {
                    syn::PathArguments::None => true,
                    syn::PathArguments::AngleBracketed(given) => given.args.iter().all(|one| {
                        matches!(one, syn::GenericArgument::Type(ty) if is_plain(ty, krate, declared, base_family, above))
                    }),
                    syn::PathArguments::Parenthesized(_) => false,
                };
                // Two types of one name in other crates: which one is meant is not known here,
                // unless resolved uniquely within the same crate or extracted contract family.
                let is_external_qualified = path.path.segments.len() >= 2
                    && !matches!(
                        path.path.segments.first().map(|s| s.ident.to_string()).as_deref(),
                        Some("crate" | "self" | "super")
                    );
                let known = declared.get(name.as_str()).map_or(&[][..], Vec::as_slice);
                let own_choice = if is_external_qualified {
                    None
                } else {
                    let mut own = known.iter().filter(|(of, _)| *of == krate);
                    match (own.next(), own.next()) {
                        (Some(one), None) => Some(*one),
                        _ => None,
                    }
                };
                let family_choice = if own_choice.is_none() && base_family.contains(&krate) {
                    let mut fam = known.iter().filter(|(of, _)| {
                        base_family.contains(of) && (!is_external_qualified || *of != krate)
                    });
                    match (fam.next(), fam.next()) {
                        (Some(one), None) => Some(*one),
                        _ => None,
                    }
                } else {
                    None
                };
                let resolved = own_choice.or(family_choice).or_else(|| match known {
                    [one] => Some(*one),
                    _ => None,
                });
                // The crate of decimal numbers is not read here. Its type has the name of the one around it.
                let is_number = is_external_qualified && path.path.segments[0].ident == "rust_decimal";
                inner
                    && (is_number
                        || PLAIN.contains(&name.as_str())
                        || resolved.is_some_and(|one| is_plain_data(one, declared, base_family, above)))
            }
            _ => false,
        }
    }
    if above.iter().any(|known| std::ptr::eq(*known, item)) {
        return true;
    }
    above.push(item);
    let plain = match item {
        Item::Struct(declaration) => {
            declaration.generics.params.is_empty()
                && declaration.fields.iter().all(|field| is_plain(&field.ty, krate, declared, base_family, above))
        }
        Item::Enum(declaration) => {
            declaration.generics.params.is_empty()
                && declaration
                    .variants
                    .iter()
                    .flat_map(|variant| &variant.fields)
                    .all(|field| is_plain(&field.ty, krate, declared, base_family, above))
        }
        _ => false,
    };
    above.pop();
    plain
}

/// The small structs that cross by value although they are no C structs of the first functions:
/// `Copy`, of plain fields that are public, or that a constructor takes and methods return, all by
/// the names of the fields.
fn by_value_structs(
    workspace: &Workspace,
    items: &[Vec<(i64, ApiItem)>],
    types: &Types,
    hand_written: &HashSet<String>,
) -> (BTreeMap<String, (String, String)>, HashMap<String, Access>) {
    const LARGEST: usize = 8;
    let mut members: HashMap<&str, Vec<(&str, &Signature)>> = HashMap::new();
    for (_, item) in items.iter().flatten() {
        if let (Some(parent), Some(signature)) = (item.parent.as_deref(), &item.signature) {
            members.entry(parent).or_default().push((item.name.as_str(), signature));
        }
    }
    let mut access = HashMap::new();
    let mut candidates = Vec::new();
    for area in AREAS {
        let mut crate_indices = Vec::new();
        if let Some(krate) = workspace.crate_index(area.krate) {
            crate_indices.push(krate);
        }
        if area.krate == "ferroui_base" {
            for sub in [
                "ferroui_geometry",
                "ferroui_platform_core",
                "ferroui_graphics_contracts",
                "ferroui_rendering_contracts",
                "ferroui_windowing_contracts",
                "ferroui_compositor",
            ] {
                if let Some(idx) = workspace.crate_index(sub) {
                    crate_indices.push(idx);
                }
            }
        } else if area.krate == "ferroui_controls" {
            for sub in [
                "ferroui_accessibility_contracts",
                "ferroui_windowing_contracts",
            ] {
                if let Some(idx) = workspace.crate_index(sub) {
                    crate_indices.push(idx);
                }
            }
        }
        if crate_indices.is_empty() {
            continue;
        }
        let expected_prefix = format!("{}::", area.krate);
        let mut names: HashMap<&str, usize> = HashMap::new();
        for &krate in &crate_indices {
            let api = &workspace.crates[krate];
            let is_extracted = api.info.ident != area.krate;
            for def in api.defs.iter().filter(|def| {
                def.is_public()
                    && def.kind == DefKind::Struct
                    && (!is_extracted || def.path().starts_with(&expected_prefix))
            }) {
                *names.entry(def.name.as_str()).or_default() += 1;
            }
        }
        for &krate in &crate_indices {
            let api = &workspace.crates[krate];
            let is_extracted = api.info.ident != area.krate;
            for def in &api.defs {
                let path = def.path();
                if def.kind != DefKind::Struct
                    || (is_extracted && !path.starts_with(&expected_prefix))
                    || names.get(def.name.as_str()) != Some(&1)
                    || !types.opaques.get(path).is_some_and(|(owner, _)| owner == area.name)
                {
                    continue;
                }
                let Some(Item::Struct(declared)) = api.code.modules[def.module].items.get(def.item)
                else {
                    continue;
                };
                let name = format!("Ferro{}{}", pascal(area.name), def.name);
                if !derives(&declared.attrs, "Copy")
                    || has_attribute(&declared.attrs, "non_exhaustive")
                    || hand_written.contains(&name)
                {
                    continue;
                }
                let Some(fields) = struct_fields(workspace, path)
                    .filter(|fields| (1..=LARGEST).contains(&fields.len()))
                else {
                    continue;
                };
                if !has_public_fields(workspace, path) {
                    let Some(found) = members.get(path).and_then(|members| access_of(path, &fields, members)) else {
                        continue;
                    };
                    access.insert(path.to_string(), found);
                }
                candidates.push((path.to_string(), area.name.to_string(), name, fields));
            }
        }
    }
    let mut found = BTreeMap::new();
    loop {
        let mut known = types.structs.clone();
        known.extend(found.clone());
        let before = found.len();
        for (path, area, name, fields) in &candidates {
            let is_plain = fields.iter().all(|(_, shape)| {
                !matches!(shape, Shape::Array(..)) && field_supported(shape, area, &known, &types.enums)
            });
            if is_plain {
                found.insert(path.clone(), (area.clone(), name.clone()));
            }
        }
        if found.len() == before {
            return (found, access);
        }
    }
}

/// The constructor and the methods that make and read every field of a struct.
fn access_of(path: &str, fields: &[(String, Shape)], members: &[(&str, &Signature)]) -> Option<Access> {
    let bare = |name: &str| name.trim_end_matches('_').to_string();
    let read = fields
        .iter()
        .map(|(field, shape)| {
            let readers: Vec<&str> = members
                .iter()
                .filter(|(_, signature)| {
                    matches!(signature.receiver, Receiver::Shared | Receiver::Value)
                        && signature.params.is_empty()
                        && signature.output.shape == *shape
                })
                .map(|(name, _)| *name)
                .collect();
            let field = bare(field);
            readers
                .iter()
                .find(|name| bare(name) == field)
                .or_else(|| readers.iter().find(|name| name.ends_with(&format!("_{field}"))))
                .map(|name| name.to_string())
        })
        .collect::<Option<Vec<String>>>()?;
    members.iter().find_map(|(name, signature)| {
        if signature.receiver != Receiver::None
            || signature.output.shape != Shape::Struct(path.to_string())
            || signature.params.len() != fields.len()
        {
            return None;
        }
        let order = signature
            .params
            .iter()
            .map(|param| {
                fields.iter().position(|(field, shape)| bare(field) == bare(&param.name) && *shape == param.shape)
            })
            .collect::<Option<Vec<usize>>>()
            // A constructor that names one parameter as it likes.
            .or_else(|| (*name == "new" && signature.params.iter().map(|param| &param.shape).eq(fields.iter().map(|(_, shape)| shape))).then(|| (0..fields.len()).collect()))?;
        Some(Access { make: name.to_string(), order, read: read.clone() })
    })
}

/// Whether `declared` is dyn-compatible (`dyn Trait` is valid in Rust).
fn is_dyn_compatible(declared: &syn::ItemTrait) -> bool {
    if !declared.generics.params.is_empty() {
        return false;
    }
    for bound in &declared.supertraits {
        if let syn::TypeParamBound::Trait(trait_bound) = bound {
            if let Some(last) = trait_bound.path.segments.last() {
                if matches!(
                    last.ident.to_string().as_str(),
                    "Sized"
                        | "Clone"
                        | "Copy"
                        | "Default"
                        | "PartialEq"
                        | "Eq"
                        | "PartialOrd"
                        | "Ord"
                        | "Hash"
                ) {
                    return false;
                }
            }
        }
    }
    for item in &declared.items {
        match item {
            syn::TraitItem::Type(_) | syn::TraitItem::Const(_) => return false,
            syn::TraitItem::Fn(function) => {
                if crate::items::has_self_sized_bound(&function.sig.generics) {
                    continue;
                }
                if function.sig.asyncness.is_some() {
                    return false;
                }
                if function
                    .sig
                    .generics
                    .params
                    .iter()
                    .any(|p| !matches!(p, syn::GenericParam::Lifetime(_)))
                {
                    return false;
                }
                let Some(receiver) = function.sig.receiver() else {
                    return false;
                };
                if receiver.reference.is_none() && receiver.colon_token.is_none() {
                    return false;
                }
                let mentions_self_or_impl = |tokens: proc_macro2::TokenStream| {
                    tokens
                        .to_string()
                        .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
                        .any(|w| w == "Self" || w == "impl")
                };
                for input in &function.sig.inputs {
                    if let syn::FnArg::Typed(typed) = input {
                        if mentions_self_or_impl(quote::ToTokens::to_token_stream(&typed.ty)) {
                            return false;
                        }
                    }
                }
                if let syn::ReturnType::Type(_, ty) = &function.sig.output {
                    if mentions_self_or_impl(quote::ToTokens::to_token_stream(ty)) {
                        return false;
                    }
                }
            }
            _ => return false,
        }
    }
    true
}

fn field_supported(
    shape: &Shape,
    owner: &str,
    structs: &BTreeMap<String, (String, String)>,
    enums: &BTreeMap<String, (String, String, String)>,
) -> bool {
    match shape {
        Shape::Prim(kind) => prim(kind).is_some(),
        Shape::Enum(path) => enums
            .get(path)
            .is_some_and(|(enum_owner, _, _)| area_uses_transitively(owner, enum_owner)),
        Shape::Struct(path) => structs
            .get(path)
            .is_some_and(|(struct_owner, _)| area_uses_transitively(owner, struct_owner)),
        Shape::Array(..) => array_form(shape).is_some(),
        _ => false,
    }
}

/// The Rust type, the C element type and the C dimensions of an array of numbers, or of arrays
/// of numbers (`[[f32; 4]; 5]`: `float name[5][4]`).
fn array_form(shape: &Shape) -> Option<(String, String, String)> {
    let Shape::Array(inner, length) = shape else {
        return None;
    };
    let length = crate::items::integer_of(length)?;
    match &**inner {
        Shape::Prim(kind) if plain_prim(kind) => {
            let ty = prim(kind)?;
            Some((
                format!("[{}; {length}]", ty.rust),
                ty.c,
                format!("[{length}]"),
            ))
        }
        array @ Shape::Array(..) => {
            let (rust, c, dimensions) = array_form(array)?;
            matches!(**inner, Shape::Array(ref item, _) if matches!(**item, Shape::Prim(_))).then(
                || {
                    (
                        format!("[{rust}; {length}]"),
                        c,
                        format!("[{length}]{dimensions}"),
                    )
                },
            )
        }
        _ => None,
    }
}

/// The fields of a value struct: (name, shape); a tuple struct's are `0`, `1`, ...
fn struct_fields(workspace: &Workspace, path: &str) -> Option<Vec<(String, Shape)>> {
    for (krate, api) in workspace.crates.iter().enumerate() {
        for def in &api.defs {
            if def.kind != DefKind::Struct || def.path() != path {
                continue;
            }
            let Some(Item::Struct(declared)) = api.code.modules[def.module].items.get(def.item)
            else {
                return None;
            };
            let context = crate::api::TypeContext::new(krate, def.module);
            return Some(
                declared
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(index, field)| {
                        (
                            field
                                .ident
                                .as_ref()
                                .map(ident_name)
                                .unwrap_or_else(|| index.to_string()),
                            workspace.shape(&context, &field.ty),
                        )
                    })
                    .collect(),
            );
        }
    }
    None
}

/// The values of the members of a unit enumeration, when every one is known.
fn enum_values(declared: &syn::ItemEnum) -> Option<Vec<(String, i64)>> {
    let mut next = 0i64;
    let mut values = Vec::new();
    for variant in &declared.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return None;
        }
        let value = match &variant.discriminant {
            Some((_, expr)) => crate::items::integer_of(&crate::code::plain_text(
                &quote::ToTokens::to_token_stream(expr),
            ))?,
            None => next,
        };
        if i32::try_from(value).is_err() {
            return None;
        }
        values.push((ident_name(&variant.ident), value));
        next = value + 1;
    }
    (!values.is_empty()).then_some(values)
}

impl Generator<'_> {
    /// A 0-argument C getter for a public `const` or `assoc_const` (#2099).
    fn plan_const(
        &self,
        item: &ApiItem,
        position: usize,
        area: &AreaSpec,
        names: &mut HashSet<String>,
    ) -> Plan<Shim> {
        let Some((ty, shape)) = &item.const_type else {
            return Err("constant has no resolved type".to_string());
        };
        if matches!(shape, Shape::Unit) {
            return Err("unit constant".to_string());
        }
        let parent = item.parent.as_deref();
        let parent_def = parent.and_then(|path| self.defs.get(path).copied());
        let (parent_name, parent_kind) = if let Some((krate, def)) = parent_def {
            let found = self.workspace.def(krate, def);
            if found.kind == DefKind::Trait || self.workspace.has_any_generics(krate, def) {
                return Err("constant on trait or generic type".to_string());
            }
            (Some(found.name.clone()), Some(found.kind))
        } else if item.kind == "assoc_const" {
            return Err("associated constant without parent definition".to_string());
        } else {
            (None, None)
        };
        let mut used = HashSet::new();
        let out = self.output(ty, shape, area.name, &mut used)?;
        if out.params.is_empty() {
            return Err("constant produced no out-parameters".to_string());
        }
        let area_c = area_c_name(area.name);
        let by_value = self.plan_form.get() == PlanForm::Value;
        let suffix = if by_value { "_by_value" } else { "" };
        let base_name = match (item.kind, &parent_name) {
            ("const", _) => format!("ferro_{area_c}_{}{suffix}", snake(&item.name)),
            (_, Some(name)) => format!("ferro_{}_{}{suffix}", snake(name), snake(&item.name)),
            _ => return Err("constant without a name".to_string()),
        };
        if self.hand_written.contains(&base_name) {
            return Err(format!(
                "the name {base_name} is a hand-written function of the core (bindings/model/hand-written.json)"
            ));
        }
        let reserved_by_other_class = parent_kind != Some(DefKind::Class)
            && parent_name.as_ref().is_some_and(|name| {
                let short = snake(name);
                self.class_short_names
                    .iter()
                    .any(|(class_short, class_area)| *class_short == short && *class_area != area.name)
            });
        let c_name = if reserved_by_other_class || names.contains(&base_name) {
            let longer = format!(
                "ferro_{area_c}_{}",
                base_name.trim_start_matches("ferro_")
            );
            if names.contains(&longer) || self.hand_written.contains(&longer) {
                return Err(format!("the name {base_name} is taken"));
            }
            longer
        } else {
            base_name
        };
        names.insert(c_name.clone());
        let mut body = Vec::new();
        body.extend(out.checks);
        body.push(format!("let result = ::{};", item.path));
        body.extend(out.writes);
        let is_unsafe = out
            .params
            .iter()
            .any(|p| p.ty.rust.starts_with("*const") || p.ty.rust.starts_with("*mut"));
        let doc = if item.doc.is_empty() {
            format!("Returns the constant `{}` (generated; see `include/ferroui_{area_c}.h`). Any thread.", item.path)
        } else {
            format!("{} Any thread.", item.doc)
        };
        Ok(Shim {
            item: position,
            c_name,
            params: out.params,
            body: self.types.in_table(body),
            doc,
            rust_path: item.path.clone(),
            is_unsafe,
            fails_without_arguments: true,
            form: if by_value { PlanForm::Value } else { PlanForm::Default },
            thread: "Any thread.",
        })
    }

    /// How a failed `Result` of an asynchronous operation becomes a `shim::Fault`.
    fn async_error_conversion(&self, error: &Shape) -> Plan<&'static str> {
        match error {
            Shape::Opaque(text) if text == "the error of the crate" || text.ends_with("Error") => {
                Ok("shim::failed_display")
            }
            _ => self.error_conversion(error),
        }
    }

    /// Converts the awaited success value `result` of an async operation into a
    /// `shim::Outcome<shim::OperationOutcome>` expression (#2073, #2098).
    fn async_outcome_expr(&self, ty: &str, shape: &Shape, area: &str) -> Plan<String> {
        let opaque = self.opaque_path(area);
        match shape {
            Shape::Unit => Ok("Ok(shim::OperationOutcome::unit())".to_string()),
            Shape::Prim("bool") => Ok("Ok(shim::OperationOutcome::value(i64::from(result)))".to_string()),
            Shape::Prim("char") => {
                Ok("Ok(shim::OperationOutcome::value(i64::from(u32::from(result))))".to_string())
            }
            Shape::Prim("i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32") => {
                Ok("Ok(shim::OperationOutcome::value(i64::from(result)))".to_string())
            }
            Shape::Prim("u64" | "isize") => {
                Ok("Ok(shim::OperationOutcome::value(result as i64))".to_string())
            }
            Shape::Prim("usize") => {
                Ok("Ok(shim::OperationOutcome::value(shim::count(result)))".to_string())
            }
            Shape::Duration => {
                Ok("Ok(shim::OperationOutcome::value(shim::microseconds(result)))".to_string())
            }
            Shape::Enum(path) => {
                let (_, to_i32) = self.enum_conversion(path, area)?;
                Ok(format!(
                    "Ok(shim::OperationOutcome::value(i64::from({to_i32}(result))))"
                ))
            }
            Shape::String => Ok("Ok(shim::OperationOutcome::text(result))".to_string()),
            Shape::Vec(item) if matches!(**item, Shape::Prim("u8")) => {
                Ok("Ok(shim::OperationOutcome::bytes(result))".to_string())
            }
            Shape::Class {
                by: ClassUse::Ref, ..
            } => Ok("Ok(shim::OperationOutcome::value(shim::handle(&result)? as i64))".to_string()),
            Shape::Struct(path) | Shape::DataEnum(path) => {
                let _ = self.opaque_clone(path, area)?;
                Ok(format!(
                    "Ok(shim::OperationOutcome::value({opaque}::insert::<::{path}>(result) as i64))"
                ))
            }
            Shape::Interface(path) => {
                self.interface_reachable(path, area)?;
                let (ptr, bounds) = parse_dyn_ptr(ty)
                    .ok_or_else(|| format!("async interface result `{ty}` is not supported"))?;
                let dyn_ty = format!("dyn ::{path}{bounds}");
                let base_dyn_ty = format!("dyn ::{path}");
                let handle_expr = match (ptr, !bounds.is_empty()) {
                    (DynPtr::Rc, false) => format!("{opaque}::insert_rc_dyn::<{dyn_ty}>(result)"),
                    (DynPtr::Rc, true) => format!(
                        "{opaque}::insert_rc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result, |v| v)"
                    ),
                    (DynPtr::Arc, false) => format!("{opaque}::insert_arc_dyn::<{dyn_ty}>(result)"),
                    (DynPtr::Arc, true) => format!(
                        "{opaque}::insert_arc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result, |v| v)"
                    ),
                    (DynPtr::Box, _) => format!("{opaque}::insert_box_dyn::<{dyn_ty}>(result)"),
                    _ => {
                        return Err(format!(
                            "async interface result `{ty}` is not owned"
                        ))
                    }
                };
                Ok(format!(
                    "Ok(shim::OperationOutcome::value({handle_expr} as i64))"
                ))
            }
            Shape::Option(inner) => {
                let inner_ty = option_inner(ty);
                match &**inner {
                    Shape::Class {
                        by: ClassUse::Ref, ..
                    } => Ok(
                        "Ok(shim::OperationOutcome::value(shim::optional_handle(result.as_ref())? as i64))"
                            .to_string(),
                    ),
                    Shape::Struct(path) | Shape::DataEnum(path) => {
                        if self.mirror(path, area).is_ok() {
                            return Err(format!(
                                "async optional value struct `{path}` is not yet mapped to an operation outcome"
                            ));
                        }
                        let _ = self.opaque_clone(path, area)?;
                        Ok(format!(
                            "Ok(shim::OperationOutcome::value({opaque}::optional_insert::<::{path}>(result) as i64))"
                        ))
                    }
                    Shape::Interface(path) => {
                        self.interface_reachable(path, area)?;
                        let (ptr, bounds) = parse_dyn_ptr(&inner_ty).ok_or_else(|| {
                            format!("async optional interface result `{ty}` is not supported")
                        })?;
                        let dyn_ty = format!("dyn ::{path}{bounds}");
                        let base_dyn_ty = format!("dyn ::{path}");
                        let handle_expr = match (ptr, !bounds.is_empty()) {
                            (DynPtr::Rc, false) => {
                                format!("{opaque}::optional_insert_rc_dyn::<{dyn_ty}>(result)")
                            }
                            (DynPtr::Rc, true) => format!(
                                "{opaque}::optional_insert_rc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result, |v| v)"
                            ),
                            (DynPtr::Arc, false) => {
                                format!("{opaque}::optional_insert_arc_dyn::<{dyn_ty}>(result)")
                            }
                            (DynPtr::Arc, true) => format!(
                                "{opaque}::optional_insert_arc_dyn_as::<{dyn_ty}, {base_dyn_ty}>(result, |v| v)"
                            ),
                            (DynPtr::Box, _) => {
                                format!("{opaque}::optional_insert_box_dyn::<{dyn_ty}>(result)")
                            }
                            _ => {
                                return Err(format!(
                                    "async optional interface result `{ty}` is not owned"
                                ))
                            }
                        };
                        Ok(format!(
                            "Ok(shim::OperationOutcome::value({handle_expr} as i64))"
                        ))
                    }
                    other => Err(format!(
                        "async optional result of shape {} is not supported",
                        other.text()
                    )),
                }
            }
            other => Err(format!(
                "async result of shape {} is not supported",
                other.text()
            )),
        }
    }

    /// Plans an owned `'static` parameter binding for an `async fn` so it can be moved into
    /// `async move { ... }` safely across `.await` (#2098).
    fn async_param(
        &self,
        raw_name: &str,
        ty: &str,
        shape: &Shape,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<ParamPlan> {
        let opaque = self.opaque_path(area);
        match shape {
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Str) => {
                let name = safe_name(raw_name, used);
                let len = out_name(&format!("{name}_length"), used);
                Ok(ParamPlan {
                    params: vec![
                        CParam {
                            name: name.clone(),
                            ty: ctype("*const c_char", "const char*"),
                            zero: "std::ptr::null()".to_string(),
                        },
                        CParam {
                            name: len.clone(),
                            ty: ctype("i64", "int64_t"),
                            zero: "0".to_string(),
                        },
                    ],
                    prelude: vec![format!(
                        "let {name} = unsafe {{ shim::text({name}, {len}) }}?.to_owned();"
                    )],
                    wrappers: Vec::new(),
                    argument: format!("&{name}"),
                    fails_on_zero: false,
                })
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Interface(_)) => {
                let Shape::Interface(path) = &**inner else {
                    unreachable!()
                };
                self.interface_reachable(path, area)?;
                let (ptr, bounds) = parse_dyn_ptr(ty)
                    .ok_or_else(|| format!("async interface parameter `{ty}` is not supported"))?;
                let name = safe_name(raw_name, used);
                let dyn_ty = format!("dyn ::{path}{bounds}");
                let (getter, arg_expr) = match ptr {
                    DynPtr::Ref => (
                        format!("{opaque}::get_rc_dyn::<{dyn_ty}>({name})?"),
                        format!("{name}.as_ref()"),
                    ),
                    DynPtr::RefRc => (
                        format!("{opaque}::get_rc_dyn::<{dyn_ty}>({name})?"),
                        format!("&{name}"),
                    ),
                    DynPtr::RefArc => (
                        format!("{opaque}::get_arc_dyn::<{dyn_ty}>({name})?"),
                        format!("&{name}"),
                    ),
                    _ => {
                        return Err(format!(
                            "async interface parameter `{ty}` borrows non-shared trait object"
                        ))
                    }
                };
                Ok(ParamPlan {
                    params: vec![CParam {
                        name: name.clone(),
                        ty: ctype("FerroHandle", "FerroHandle"),
                        zero: "0".to_string(),
                    }],
                    prelude: vec![format!("let {name} = {getter};")],
                    wrappers: Vec::new(),
                    argument: arg_expr,
                    fails_on_zero: true,
                })
            }
            Shape::Option(inner) => {
                if let Shape::Ref {
                    inner: target,
                    mutable: false,
                } = &**inner
                {
                    if let Shape::Interface(path) = &**target {
                        self.interface_reachable(path, area)?;
                        let inner_ty = option_inner(ty);
                        let (ptr, bounds) = parse_dyn_ptr(&inner_ty).ok_or_else(|| {
                            format!("async optional interface parameter `{ty}` is not supported")
                        })?;
                        let name = safe_name(raw_name, used);
                        let dyn_ty = format!("dyn ::{path}{bounds}");
                        let (getter, arg_expr) = match ptr {
                            DynPtr::Ref => (
                                format!("{opaque}::optional_get_rc_dyn::<{dyn_ty}>({name})?"),
                                format!("{name}.as_deref()"),
                            ),
                            DynPtr::RefRc => (
                                format!("{opaque}::optional_get_rc_dyn::<{dyn_ty}>({name})?"),
                                format!("{name}.as_ref()"),
                            ),
                            DynPtr::RefArc => (
                                format!("{opaque}::optional_get_arc_dyn::<{dyn_ty}>({name})?"),
                                format!("{name}.as_ref()"),
                            ),
                            _ => {
                                return Err(format!(
                                    "async optional interface parameter `{ty}` borrows non-shared trait object"
                                ))
                            }
                        };
                        return Ok(ParamPlan {
                            params: vec![CParam {
                                name: name.clone(),
                                ty: ctype("FerroHandle", "FerroHandle"),
                                zero: "0".to_string(),
                            }],
                            prelude: vec![format!("let {name} = {getter};")],
                            wrappers: Vec::new(),
                            argument: arg_expr,
                            fails_on_zero: false,
                        });
                    }
                }
                let plan = self.param(raw_name, ty, shape, area, used)?;
                if !plan.wrappers.is_empty() {
                    return Err(format!(
                        "async parameter `{raw_name}` borrows a value across await"
                    ));
                }
                Ok(plan)
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Struct(_) | Shape::DataEnum(_)) => {
                let (Shape::Struct(path) | Shape::DataEnum(path)) = &**inner else {
                    unreachable!()
                };
                if self.mirror(path, area).is_ok() {
                    let plan = self.param(raw_name, ty, shape, area, used)?;
                    if !plan.wrappers.is_empty() {
                        return Err(format!(
                            "async parameter `{raw_name}` borrows a value across await"
                        ));
                    }
                    return Ok(plan);
                }
                let is_clone = self.opaque_clone(path, area)?;
                if !is_clone {
                    return Err(format!(
                        "async parameter `{raw_name}` borrows non-Clone `{path}` across await"
                    ));
                }
                let name = safe_name(raw_name, used);
                Ok(ParamPlan {
                    params: vec![CParam {
                        name: name.clone(),
                        ty: ctype("FerroHandle", "FerroHandle"),
                        zero: "0".to_string(),
                    }],
                    prelude: vec![format!(
                        "let {name} = {opaque}::clone_value::<::{path}>({name})?;"
                    )],
                    wrappers: Vec::new(),
                    argument: format!("&{name}"),
                    fails_on_zero: true,
                })
            }
            Shape::Ref { mutable: true, .. } => Err(format!(
                "async parameter `{raw_name}` borrows a mutable reference across await"
            )),
            _ => {
                let plan = self.param(raw_name, ty, shape, area, used)?;
                if !plan.wrappers.is_empty() {
                    return Err(format!(
                        "async parameter `{raw_name}` borrows a value across await"
                    ));
                }
                Ok(plan)
            }
        }
    }

    /// Generates a `ferro_operation_*`-backed C ABI wrapper for an `async fn` or future-returning
    /// function (#2073, #2098).
    fn plan_async(
        &self,
        item: &ApiItem,
        position: usize,
        area: &AreaSpec,
        names: &mut HashSet<String>,
    ) -> Plan<Shim> {
        let signature = item.signature.as_ref().ok_or("no signature")?;
        let (is_async_fn, inner_ty, inner_shape) = if signature.is_async {
            (
                true,
                signature.output.ty.clone(),
                signature.output.shape.clone(),
            )
        } else if let Shape::Future(inner) = &signature.output.shape {
            (false, future_inner_ty(&signature.output.ty), (**inner).clone())
        } else {
            return Err("not an asynchronous function".to_string());
        };
        let (ok_ty, ok_shape, error_conv) = match &inner_shape {
            Shape::Result(ok, error) => {
                let extracted = inner_ty
                    .trim()
                    .strip_prefix("Result<")
                    .or_else(|| inner_ty.trim().strip_prefix("io::Result<"))
                    .or_else(|| inner_ty.trim().strip_prefix("std::io::Result<"))
                    .and_then(|rest| {
                        rest.rsplit_once(',')
                            .map(|(ok, _)| ok.trim().to_string())
                            .or_else(|| rest.strip_suffix('>').map(|ok| ok.trim().to_string()))
                    })
                    .unwrap_or_default();
                (
                    extracted,
                    (**ok).clone(),
                    Some(self.async_error_conversion(error)?),
                )
            }
            other => (inner_ty, other.clone(), None),
        };
        let outcome_expr = self.async_outcome_expr(&ok_ty, &ok_shape, area.name)?;

        let parent = item.parent.as_deref();
        let parent_def = parent.and_then(|path| self.defs.get(path).copied());
        let parent_kind = parent_def.map(|(krate, def)| self.workspace.def(krate, def).kind);
        let parent_name =
            parent_def.map(|(krate, def)| self.workspace.def(krate, def).name.clone());
        let mut used = HashSet::new();
        let mut params = Vec::new();
        let mut prelude = Vec::new();
        let mut wrappers: Vec<(String, String)> = Vec::new();
        let mut arguments = Vec::new();
        let opaque = self.opaque_path(area.name);

        if is_async_fn {
            match (&signature.receiver, parent_kind) {
                (Receiver::None, Some(DefKind::Trait)) => {
                    return Err(
                        "static trait method without receiver cannot be dispatched on dyn Trait"
                            .to_string(),
                    );
                }
                (Receiver::None, _) => {}
                (Receiver::Shared, Some(DefKind::Class)) => {
                    used.insert("object".to_string());
                    params.push(CParam {
                        name: "object".to_string(),
                        ty: ctype("FerroHandle", "FerroHandle"),
                        zero: "0".to_string(),
                    });
                    prelude.push(format!(
                        "let receiver = shim::object::<::{}>(object)?;",
                        parent.unwrap_or_default()
                    ));
                    arguments.push("&receiver".to_string());
                }
                (Receiver::Value, Some(DefKind::Struct | DefKind::Enum)) => {
                    let parent_path = parent.unwrap_or_default();
                    let is_clone = self.opaque_clone(parent_path, area.name)?;
                    let fetch = if is_clone { "clone_value" } else { "take" };
                    used.insert("this".to_string());
                    params.push(CParam {
                        name: "this".to_string(),
                        ty: ctype("FerroHandle", "FerroHandle"),
                        zero: "0".to_string(),
                    });
                    prelude.push(format!(
                        "let receiver = {opaque}::{fetch}::<::{parent_path}>(this)?;"
                    ));
                    arguments.push("receiver".to_string());
                }
                (Receiver::Shared, Some(DefKind::Struct | DefKind::Enum)) => {
                    let parent_path = parent.unwrap_or_default();
                    if self.mirror(parent_path, area.name).is_ok() {
                        let (mirror, c_name) = self.mirror(parent_path, area.name)?;
                        used.insert("this".to_string());
                        params.push(CParam {
                            name: "this".to_string(),
                            ty: CType {
                                rust: format!("*const {mirror}"),
                                c: format!("const {c_name}*"),
                            },
                            zero: "std::ptr::null()".to_string(),
                        });
                        prelude.push(
                            "let receiver = unsafe { shim::value(this) }?.into_rust()?;".to_string(),
                        );
                        arguments.push("&receiver".to_string());
                    } else {
                        let is_clone = self.opaque_clone(parent_path, area.name)?;
                        if !is_clone {
                            return Err(format!(
                                "async method borrows non-Clone receiver `{parent_path}` across await"
                            ));
                        }
                        used.insert("this".to_string());
                        params.push(CParam {
                            name: "this".to_string(),
                            ty: ctype("FerroHandle", "FerroHandle"),
                            zero: "0".to_string(),
                        });
                        prelude.push(format!(
                            "let receiver = {opaque}::clone_value::<::{parent_path}>(this)?;"
                        ));
                        arguments.push("&receiver".to_string());
                    }
                }
                (Receiver::Exclusive, _) => {
                    return Err("async method borrows `&mut self` across await".to_string());
                }
                (receiver, kind) => {
                    return Err(format!(
                        "async receiver {} of a {kind:?} is not supported",
                        receiver.name()
                    ));
                }
            }
            for param in &signature.params {
                let plan = self.async_param(&param.name, &param.ty, &param.shape, area.name, &mut used)?;
                params.extend(plan.params);
                prelude.extend(plan.prelude);
                arguments.push(plan.argument);
            }
        } else {
            // Non-async function returning a `'static` Future directly (e.g. `Pin<Box<dyn Future>>`,
            // `impl Future + 'static`): construct the future synchronously inside any borrow wrappers,
            // then move the owned future into `shim::spawn_operation`.
            match (&signature.receiver, parent_kind) {
                (Receiver::None, Some(DefKind::Trait)) => {
                    return Err(
                        "static trait method without receiver cannot be dispatched on dyn Trait"
                            .to_string(),
                    );
                }
                (Receiver::None, _) => {}
                (Receiver::Shared, Some(DefKind::Class)) => {
                    used.insert("object".to_string());
                    params.push(CParam {
                        name: "object".to_string(),
                        ty: ctype("FerroHandle", "FerroHandle"),
                        zero: "0".to_string(),
                    });
                    prelude.push(format!(
                        "let receiver = shim::object::<::{}>(object)?;",
                        parent.unwrap_or_default()
                    ));
                    arguments.push("&receiver".to_string());
                }
                (Receiver::Shared, Some(DefKind::Struct | DefKind::Enum)) => {
                    let parent_path = parent.unwrap_or_default();
                    let _ = self.opaque_clone(parent_path, area.name)?;
                    used.insert("this".to_string());
                    params.push(CParam {
                        name: "this".to_string(),
                        ty: ctype("FerroHandle", "FerroHandle"),
                        zero: "0".to_string(),
                    });
                    wrappers.push((
                        format!("{opaque}::with::<::{parent_path}, _>(this, |receiver| {{"),
                        "})?".to_string(),
                    ));
                    arguments.push("receiver".to_string());
                }
                (Receiver::Shared, Some(DefKind::Trait)) => {
                    let parent_path = parent.unwrap_or_default();
                    self.interface_reachable(parent_path, area.name)?;
                    used.insert("this".to_string());
                    params.push(CParam {
                        name: "this".to_string(),
                        ty: ctype("FerroHandle", "FerroHandle"),
                        zero: "0".to_string(),
                    });
                    wrappers.push((
                        format!("{opaque}::with_dyn::<dyn ::{parent_path}, _>(this, |receiver| {{"),
                        "})?".to_string(),
                    ));
                    arguments.push("receiver".to_string());
                }
                (receiver, kind) => {
                    return Err(format!(
                        "future-returning receiver {} of a {kind:?} is not supported",
                        receiver.name()
                    ));
                }
            }
            for param in &signature.params {
                let plan = self.param(&param.name, &param.ty, &param.shape, area.name, &mut used)?;
                params.extend(plan.params);
                prelude.extend(plan.prelude);
                wrappers.extend(plan.wrappers);
                arguments.push(plan.argument);
            }
        }

        if KEPT_BY_THE_FRAMEWORK
            .iter()
            .any(|(name, _)| item.path.ends_with(name))
        {
            let (_, why) = KEPT_BY_THE_FRAMEWORK
                .iter()
                .find(|(name, _)| item.path.ends_with(name))
                .copied()
                .unwrap_or_default();
            return Err(why.to_string());
        }
        let call_path = match (item.kind, parent) {
            ("function", _) => format!("::{}", item.path),
            (_, Some(parent)) => crate::api::operator_call(&item.name)
                .unwrap_or_else(|| format!("::{parent}::{}", item.name)),
            _ => return Err("a member without its type".to_string()),
        };
        let area_c = area_c_name(area.name);
        let base_name = match (item.kind, &parent_name) {
            ("function", _) => format!("ferro_{area_c}_{}", snake(&item.name)),
            (_, Some(name)) => format!("ferro_{}_{}", snake(name), snake(&item.name)),
            _ => return Err("a member without its type".to_string()),
        };
        if self.hand_written.contains(&base_name) {
            return Err(format!(
                "the name {base_name} is a hand-written function of the core (bindings/model/hand-written.json)"
            ));
        }
        let reserved_by_other_class = parent_kind != Some(DefKind::Class)
            && parent_name.as_ref().is_some_and(|name| {
                let short = snake(name);
                self.class_short_names
                    .iter()
                    .any(|(class_short, class_area)| *class_short == short && *class_area != area.name)
            });
        let c_name = if reserved_by_other_class || names.contains(&base_name) {
            let longer = format!(
                "ferro_{area_c}_{}",
                base_name.trim_start_matches("ferro_")
            );
            if names.contains(&longer) || self.hand_written.contains(&longer) {
                return Err(format!("the name {base_name} is taken"));
            }
            longer
        } else {
            base_name
        };
        names.insert(c_name.clone());

        let op_name = out_name("operation", &mut used);
        params.push(CParam {
            name: op_name.clone(),
            ty: ctype("*mut i64", "int64_t*"),
            zero: "std::ptr::null_mut()".to_string(),
        });

        let mut body = Vec::new();
        body.push(format!("let {op_name} = unsafe {{ shim::out({op_name}) }}?;"));
        let checked_by_handle = matches!(
            (&signature.receiver, parent_kind),
            (Receiver::Shared, Some(DefKind::Class))
        );
        if !checked_by_handle {
            body.push("shim::ui()?;".to_string());
        }
        body.extend(prelude);

        let call = format!("{call_path}({})", arguments.join(", "));
        let await_tail = match error_conv {
            Some(convert) if matches!(ok_shape, Shape::Unit) => format!(
                "if let Err(error) = result {{ return Err({convert}(&error)); }}\n            {outcome_expr}"
            ),
            Some(convert) => format!(
                "let result = match result {{ Ok(result) => result, Err(error) => return Err({convert}(&error)) }};\n            {outcome_expr}"
            ),
            None => outcome_expr,
        };

        if is_async_fn {
            let bind_result = if matches!(ok_shape, Shape::Unit) && error_conv.is_none() {
                format!("{call}.await;\n            {await_tail}")
            } else {
                format!("let result = {call}.await;\n            {await_tail}")
            };
            body.push(format!(
                "let id = shim::spawn_operation(async move {{\n            {bind_result}\n        }})?;"
            ));
        } else {
            if wrappers.is_empty() {
                body.push(format!("let future = {call};"));
            } else {
                let mut expr = format!("Ok({call})");
                for (open, close) in wrappers.into_iter().rev() {
                    expr = format!("{open}\n            {expr}\n        {close}");
                }
                body.push(format!("let future = {expr};"));
            }
            let bind_result = if matches!(ok_shape, Shape::Unit) && error_conv.is_none() {
                format!("future.await;\n            {await_tail}")
            } else {
                format!("let result = future.await;\n            {await_tail}")
            };
            body.push(format!(
                "let id = shim::spawn_operation(async move {{\n            {bind_result}\n        }})?;"
            ));
        }
        body.push(format!("{op_name}.set(id);"));

        Ok(Shim {
            item: position,
            c_name,
            params,
            body: self.types.in_table(body),
            doc: String::new(),
            rust_path: item.path.clone(),
            is_unsafe: true,
            fails_without_arguments: true,
            form: PlanForm::Default,
            thread: "UI thread only.",
        })
    }

    /// The generated function of an item, or why there is none.
    fn plan(
        &self,
        item: &ApiItem,
        position: usize,
        area: &AreaSpec,
        names: &mut HashSet<String>,
        form: PlanForm,
    ) -> Plan<Shim> {
        if item.self_sized {
            return Err("trait method requires `where Self: Sized`".to_string());
        }
        let signature = item.signature.as_ref().ok_or("no signature")?;
        if matches!(signature.output.shape, Shape::Never) {
            return Err("it never returns".to_string());
        }
        if signature.is_async || matches!(signature.output.shape, Shape::Future(_)) {
            if form != PlanForm::Default {
                return Err("alternate form is not applicable to an async operation".to_string());
            }
            self.plan_form.set(PlanForm::Default);
            return self.plan_async(item, position, area, names);
        }
        self.plan_form.set(form);
        if form == PlanForm::View && !returns_sequence(&signature.output.shape) {
            return Err("no sequence to view".to_string());
        }
        if form == PlanForm::Buffer
            && !returns_locked_framebuffer(&signature.output.ty, &signature.output.shape)
        {
            return Err("no framebuffer to lock".to_string());
        }
        if form == PlanForm::Value && !self.has_small_struct(item) {
            return Err("no small struct".to_string());
        }
        let parent = item.parent.as_deref();
        let parent_def = parent.and_then(|path| self.defs.get(path).copied());
        let parent_kind = parent_def.map(|(krate, def)| self.workspace.def(krate, def).kind);
        let parent_name =
            parent_def.map(|(krate, def)| self.workspace.def(krate, def).name.clone());
        let mut used = HashSet::new();
        let mut params = Vec::new();
        let mut prelude = Vec::new();
        let mut wrappers: Vec<(String, String)> = Vec::new();
        let mut arguments = Vec::new();
        let mut writes_back = Vec::new();
        let mut fails = item.thread == "ui";
        // The receiver; the arguments of a routed event are those of the event being handled.
        let event_form = signature.receiver == Receiver::Shared
            && parent.is_some_and(|path| self.event_args.contains(path));
        match (&signature.receiver, parent_kind) {
            (Receiver::None, Some(DefKind::Trait)) => {
                return Err("static trait method without receiver cannot be dispatched on dyn Trait".to_string());
            }
            (Receiver::None, _) => {}
            (Receiver::Shared, _) if event_form => {
                arguments.push("receiver".to_string());
                fails = true;
            }
            (Receiver::Shared, Some(DefKind::Class)) => {
                used.insert("object".to_string());
                params.push(CParam {
                    name: "object".to_string(),
                    ty: ctype("FerroHandle", "FerroHandle"),
                    zero: "0".to_string(),
                });
                prelude.push(format!(
                    "let receiver = shim::object::<::{}>(object)?;",
                    parent.unwrap_or_default()
                ));
                arguments.push("&receiver".to_string());
                fails = true;
            }
            (
                Receiver::Shared | Receiver::SharedStatic | Receiver::Value | Receiver::Exclusive,
                Some(DefKind::Struct),
            ) => {
                let parent_path = parent.unwrap_or_default();
                if let Ok((mirror, c_name)) = self.mirror(parent_path, area.name) {
                    if signature.receiver == Receiver::SharedStatic {
                        return Err("`&'static self` on a value struct is not in this wave".to_string());
                    }
                    used.insert("this".to_string());
                    let mutable = signature.receiver == Receiver::Exclusive;
                    params.push(CParam {
                        name: "this".to_string(),
                        ty: if mutable {
                            CType {
                                rust: format!("*mut {mirror}"),
                                c: format!("{c_name}*"),
                            }
                        } else {
                            CType {
                                rust: format!("*const {mirror}"),
                                c: format!("const {c_name}*"),
                            }
                        },
                        zero: if mutable {
                            "std::ptr::null_mut()"
                        } else {
                            "std::ptr::null()"
                        }
                        .to_string(),
                    });
                    if mutable {
                        prelude.push("let target = unsafe { shim::out(this) }?;".to_string());
                        prelude.push("let mut receiver = unsafe { shim::value(this.cast_const()) }?.into_rust()?;".to_string());
                        arguments.push("&mut receiver".to_string());
                        writes_back.push(format!("target.set({mirror}::from_rust(&receiver));"));
                    } else {
                        prelude.push(
                            "let receiver = unsafe { shim::value(this) }?.into_rust()?;".to_string(),
                        );
                        arguments.push(
                            if signature.receiver == Receiver::Shared {
                                "&receiver"
                            } else {
                                "receiver"
                            }
                            .to_string(),
                        );
                    }
                    fails = true;
                } else {
                    let is_clone = self.opaque_clone(parent_path, area.name)?;
                    let opaque = self.opaque_path(area.name);
                    used.insert("this".to_string());
                    params.push(CParam {
                        name: "this".to_string(),
                        ty: ctype("FerroHandle", "FerroHandle"),
                        zero: "0".to_string(),
                    });
                    match signature.receiver {
                        Receiver::Shared => {
                            wrappers.push((
                                format!("{opaque}::with::<::{parent_path}, _>(this, |receiver| {{"),
                                "})?;".to_string(),
                            ));
                            arguments.push("receiver".to_string());
                        }
                        Receiver::SharedStatic => {
                            prelude.push(format!(
                                "let receiver = {opaque}::get_static::<::{parent_path}>(this)?;"
                            ));
                            arguments.push("receiver".to_string());
                        }
                        Receiver::Exclusive => {
                            wrappers.push((
                                format!(
                                    "{opaque}::with_mut::<::{parent_path}, _>(this, |receiver| {{"
                                ),
                                "})?;".to_string(),
                            ));
                            arguments.push("receiver".to_string());
                        }
                        Receiver::Value => {
                            let fetch = if is_clone { "clone_value" } else { "take" };
                            prelude.push(format!(
                                "let receiver = {opaque}::{fetch}::<::{parent_path}>(this)?;"
                            ));
                            arguments.push("receiver".to_string());
                        }
                        _ => unreachable!(),
                    }
                    fails = true;
                }
            }
            (
                Receiver::Shared | Receiver::SharedStatic | Receiver::Value | Receiver::Exclusive,
                Some(DefKind::Enum),
            ) => {
                let parent_path = parent.unwrap_or_default();
                if let Ok((from, _)) = self.enum_conversion(parent_path, area.name) {
                    if signature.receiver == Receiver::Exclusive
                        || signature.receiver == Receiver::SharedStatic
                    {
                        return Err(format!(
                            "`{}` on a unit enum is not in this wave",
                            signature.receiver.name()
                        ));
                    }
                    used.insert("this".to_string());
                    params.push(CParam {
                        name: "this".to_string(),
                        ty: ctype("i32", "int32_t"),
                        zero: "-1".to_string(),
                    });
                    prelude.push(format!("let receiver = {from}(this)?;"));
                    arguments.push(
                        if signature.receiver == Receiver::Shared {
                            "&receiver"
                        } else {
                            "receiver"
                        }
                        .to_string(),
                    );
                    fails = true;
                } else {
                    let is_clone = self.opaque_clone(parent_path, area.name)?;
                    let opaque = self.opaque_path(area.name);
                    used.insert("this".to_string());
                    params.push(CParam {
                        name: "this".to_string(),
                        ty: ctype("FerroHandle", "FerroHandle"),
                        zero: "0".to_string(),
                    });
                    match signature.receiver {
                        Receiver::Shared => {
                            wrappers.push((
                                format!("{opaque}::with::<::{parent_path}, _>(this, |receiver| {{"),
                                "})?;".to_string(),
                            ));
                            arguments.push("receiver".to_string());
                        }
                        Receiver::SharedStatic => {
                            prelude.push(format!(
                                "let receiver = {opaque}::get_static::<::{parent_path}>(this)?;"
                            ));
                            arguments.push("receiver".to_string());
                        }
                        Receiver::Exclusive => {
                            wrappers.push((
                                format!(
                                    "{opaque}::with_mut::<::{parent_path}, _>(this, |receiver| {{"
                                ),
                                "})?;".to_string(),
                            ));
                            arguments.push("receiver".to_string());
                        }
                        Receiver::Value => {
                            let fetch = if is_clone { "clone_value" } else { "take" };
                            prelude.push(format!(
                                "let receiver = {opaque}::{fetch}::<::{parent_path}>(this)?;"
                            ));
                            arguments.push("receiver".to_string());
                        }
                        _ => unreachable!(),
                    }
                    fails = true;
                }
            }
            (Receiver::Typed(text), Some(DefKind::Struct | DefKind::Enum)) => {
                let parent_path = parent.unwrap_or_default();
                let _ = self.opaque_clone(parent_path, area.name)?;
                let opaque = self.opaque_path(area.name);
                let compact: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
                let get = match compact.as_str() {
                    "Rc<Self>" | "std::rc::Rc<Self>" => "get_rc",
                    "Arc<Self>" | "std::sync::Arc<Self>" => "get_arc",
                    _ => return Err(format!("the receiver `self: {text}`")),
                };
                used.insert("this".to_string());
                params.push(CParam {
                    name: "this".to_string(),
                    ty: ctype("FerroHandle", "FerroHandle"),
                    zero: "0".to_string(),
                });
                prelude.push(format!(
                    "let receiver = {opaque}::{get}::<::{parent_path}>(this)?;"
                ));
                arguments.push("receiver".to_string());
                fails = true;
            }
            (Receiver::Shared | Receiver::Exclusive, Some(DefKind::Trait)) => {
                let parent_path = parent.unwrap_or_default();
                self.interface_reachable(parent_path, area.name)?;
                let opaque = self.opaque_path(area.name);
                let with_fn = if signature.receiver == Receiver::Exclusive {
                    "with_mut_dyn"
                } else {
                    "with_dyn"
                };
                used.insert("this".to_string());
                params.push(CParam {
                    name: "this".to_string(),
                    ty: ctype("FerroHandle", "FerroHandle"),
                    zero: "0".to_string(),
                });
                wrappers.push((
                    format!("{opaque}::{with_fn}::<dyn ::{parent_path}, _>(this, |receiver| {{"),
                    "})?;".to_string(),
                ));
                arguments.push("receiver".to_string());
                fails = true;
            }
            (receiver, kind) => {
                return Err(format!("the receiver {} of a {kind:?}", receiver.name()))
            }
        }
        // A sequence changed in place is an in-out parameter: after the other inputs, before the
        // out-parameters (the convention of the header, #2109).
        let mut in_place = Vec::new();
        for param in &signature.params {
            let plan = self.param(&param.name, &param.ty, &param.shape, area.name, &mut used)?;
            let late = matches!(&param.shape, Shape::Ref { inner, mutable: true } if matches!(**inner, Shape::Slice(_)));
            if late {
                in_place.extend(plan.params);
            } else {
                params.extend(plan.params);
            }
            prelude.extend(plan.prelude);
            wrappers.extend(plan.wrappers);
            arguments.push(plan.argument);
            if plan.fails_on_zero {
                fails = true;
            }
        }
        params.extend(in_place);
        // The result: unwrapped from a `Result`, then written to out-parameters.
        let (result_ty, result_shape, error) = match &signature.output.shape {
            Shape::Result(ok, error) => {
                let ok_ty = signature
                    .output
                    .ty
                    .trim()
                    .strip_prefix("Result<")
                    .and_then(|rest| rest.rsplit_once(',').map(|(ok, _)| ok.trim().to_string()))
                    .unwrap_or_default();
                (ok_ty, (**ok).clone(), Some(self.error_conversion(error)?))
            }
            other => (signature.output.ty.clone(), other.clone(), None),
        };
        let out = self.output(&result_ty, &result_shape, area.name, &mut used)?;
        if !out.params.is_empty() {
            fails = true;
        }
        // Functions the framework keeps to itself on purpose, with a check of its own that only
        // the code it names calls them.
        if KEPT_BY_THE_FRAMEWORK
            .iter()
            .any(|(name, _)| item.path.ends_with(name))
        {
            let (_, why) = KEPT_BY_THE_FRAMEWORK
                .iter()
                .find(|(name, _)| item.path.ends_with(name))
                .copied()
                .unwrap_or_default();
            return Err(why.to_string());
        }
        let call_path = match (item.kind, parent) {
            ("function", _) => format!("::{}", item.path),
            (_, Some(parent)) => crate::api::operator_call(&item.name)
                .unwrap_or_else(|| format!("::{parent}::{}", item.name)),
            _ => return Err("a member without its type".to_string()),
        };
        // The name: `ferro_<type>_<member>`, `ferro_<area>_<function>`. A name of the hand-written
        // core (`bindings/model/hand-written.json`) is never generated: the item is left out, so a
        // hand-written function that takes a name replaces the generated one, and no generated
        // function changes its name. A name another generated function took gets the area in
        // front.
        let suffix = match form {
            PlanForm::Default => "",
            PlanForm::View => "_view",
            PlanForm::Buffer => "_buffer",
            PlanForm::Value => "_by_value",
        };
        let parent_name = if event_form {
            parent_name.map(|name| format!("Event{name}"))
        } else {
            parent_name
        };
        let area_c = area_c_name(area.name);
        let base_name = match (item.kind, &parent_name) {
            ("function", _) => format!("ferro_{area_c}_{}{suffix}", snake(&item.name)),
            (_, Some(name)) => format!("ferro_{}_{}{suffix}", snake(name), snake(&item.name)),
            _ => return Err("a member without its type".to_string()),
        };
        if self.hand_written.contains(&base_name) {
            return Err(format!(
                "the name {base_name} is a hand-written function of the core (bindings/model/hand-written.json)"
            ));
        }
        let reserved_by_other_class = !event_form
            && parent_kind != Some(DefKind::Class)
            && parent_name.as_ref().is_some_and(|name| {
                let short = snake(name);
                self.class_short_names
                    .iter()
                    .any(|(class_short, class_area)| *class_short == short && *class_area != area.name)
            });
        let c_name = if reserved_by_other_class || names.contains(&base_name) {
            let longer = format!(
                "ferro_{area_c}_{}",
                base_name.trim_start_matches("ferro_")
            );
            if names.contains(&longer) || self.hand_written.contains(&longer) {
                return Err(format!("the name {base_name} is taken"));
            }
            longer
        } else {
            base_name
        };
        names.insert(c_name.clone());
        let mut body = Vec::new();
        // A callback takes its user data first: every later failure drops it, which releases it.
        let (callbacks, prelude): (Vec<String>, Vec<String>) = prelude
            .into_iter()
            .partition(|line| line.contains("shim::callback("));
        body.extend(callbacks);
        body.extend(out.checks);
        // A member of a class checks the thread with its handle; the rest of the UI thread here.
        let checked_by_handle = matches!(
            (&signature.receiver, parent_kind),
            (Receiver::Shared, Some(DefKind::Class))
        );
        if item.thread == "ui" && !checked_by_handle {
            body.push("shim::ui()?;".to_string());
        }
        body.extend(prelude);
        // The arguments of an accessor of the event being handled are worked out before the
        // closure that reads the event (a failure returns from the function, not the closure).
        if event_form && wrappers.is_empty() {
            for (position, argument) in arguments.iter_mut().enumerate().skip(1) {
                body.push(format!("let argument{position} = {argument};"));
                *argument = format!("argument{position}");
            }
        }
        let call = format!("{call_path}({})", arguments.join(", "));
        let bind = if matches!(result_shape, Shape::Unit) && error.is_none() {
            String::new()
        } else {
            "let result = ".to_string()
        };
        // The call, its result and the writes; for an accessor of the event being handled, all
        // inside the closure that reads the event (a borrowed result does not outlive it).
        let mut tail = Vec::new();
        match error {
            Some(convert) if matches!(result_shape, Shape::Unit) => {
                tail.push(format!("if let Err(error) = {call} {{\n            return Err({convert}(&error));\n        }}"));
            }
            Some(convert) => {
                tail.push(format!("let result = match {call} {{\n            Ok(result) => result,\n            Err(error) => return Err({convert}(&error)),\n        }};"));
            }
            None if bind.is_empty() => tail.push(format!("{call};")),
            None => tail.push(format!("{bind}{call};")),
        }
        tail.extend(out.writes);
        tail.extend(writes_back);
        if event_form {
            let mut inner = tail;
            for (open, close) in wrappers.into_iter().rev() {
                let mut wrapped = vec![open];
                wrapped.extend(inner.into_iter().map(|line| format!("    {line}")));
                wrapped.push("    Ok(())".to_string());
                wrapped.push(close);
                inner = wrapped;
            }
            body.push(format!(
                "shim::event_args(|receiver: &::{}| -> shim::Outcome<()> {{\n            {}\n            Ok(())\n        }})??;",
                parent.unwrap_or_default(),
                inner.join("\n            ")
            ));
        } else if !wrappers.is_empty() {
            let mut inner = tail;
            for (open, close) in wrappers.into_iter().rev() {
                let mut wrapped = vec![open];
                wrapped.extend(inner.into_iter().map(|line| format!("    {line}")));
                wrapped.push("    Ok(())".to_string());
                wrapped.push(close);
                inner = wrapped;
            }
            body.extend(inner);
        } else {
            body.extend(tail);
        }
        params.extend(out.params);
        let is_unsafe = params.iter().any(|param| param.ty.rust.starts_with('*'));
        Ok(Shim {
            item: position,
            c_name,
            params,
            body: self.types.in_table(body),
            // The documentation of the item is in the reference documentation (#2106), not in the
            // committed header: an edit of a doc comment does not change the generated ABI.
            doc: String::new(),
            rust_path: item.path.clone(),
            is_unsafe,
            fails_without_arguments: fails,
            form,
            thread: if event_form {
                "UI thread only. In a handler of the event."
            } else if item.thread == "ui" {
                "UI thread only."
            } else {
                "Any thread."
            },
        })
    }

    /// The files of an area crate: `generated.rs`, `generated_tests.rs` and the header.
    fn area_files(&self, area: &AreaSpec, shims: &[Shim]) -> Vec<(String, String)> {
        let mut rust = String::new();
        let mut header = String::new();
        let area_c = area_c_name(area.name);
        let guard = format!("FERROUI_{}_H", area_c.to_uppercase());
        let _ = writeln!(
            header,
            "/* The generated C ABI of `{}` (docs/c-abi-generator.md, section 7).\n *\n * Generated by ferroui-capi-gen from the API model: do not edit. Write it again with\n * python3 scripts/generate_api_model.py\n */\n\n#ifndef {guard}\n#define {guard}\n\n#include <stdbool.h>\n#include <stdint.h>\n#include \"ferroui.h\"",
            area.krate
        );
        for used in area.uses {
            let _ = writeln!(header, "#include \"ferroui_{}.h\"", area_c_name(used));
        }
        let _ = writeln!(header);
        if let Some(c_guard) = target_c_guard(area.name) {
            if c_guard.contains("TARGET_OS_IPHONE") {
                header.push_str("#ifdef __APPLE__\n#include <TargetConditionals.h>\n#endif\n\n");
            }
            let _ = writeln!(header, "#if {c_guard}\n");
        }
        if area.name == "base" {
            // The views of sequences (memory.rs, #2097) and opaque handles (opaque.rs, #2099), shared by every area.
            header.push_str(
                "/* A sequence owned by the ABI until ferro_slice_release: the result of a `_view`\n * function, moved into the view with no copy (docs/c-abi-generator.md, section 8). */\ntypedef struct FerroSlice {\n    const void* data;\n    int64_t count;\n    int64_t item_size;\n    int64_t token;\n} FerroSlice;\n\n#ifdef __cplusplus\nextern \"C\" {\n#endif\n\n// Releases a view: its memory is freed and its token is no longer valid (FERRO_NOT_FOUND for a\n// token that was released or never issued). UI thread only.\nFerroStatus ferro_slice_release(int64_t token);\n\n// Describes a locked framebuffer opaque handle (ferro_writeable_bitmap_lock, etc.) in a zero-copy\n// FerroBuffer descriptor without copying pixels (#2069, #2097). Any thread.\nFerroStatus ferro_framebuffer_buffer(FerroHandle framebuffer, FerroBuffer* out);\n\n// Counts one more reference to an opaque handle issued by a generated area function (FERRO_OK, or\n// a negative status for a released or unknown handle). Any thread.\nFerroStatus ferro_opaque_retain(FerroHandle handle);\n\n// Releases one reference to an opaque handle; frees the underlying value and retires the handle\n// when the reference count reaches zero (FERRO_OK, or a negative status for a released or unknown\n// handle). Any thread.\nFerroStatus ferro_opaque_release(FerroHandle handle);\n\n#ifdef __cplusplus\n}\n#endif\n\n",
            );
        }
        let _ = writeln!(
            rust,
            "// @generated by ferroui-capi-gen from the API model (python3 scripts/generate_api_model.py): do not edit.\n//! The generated functions, C structs and enumeration conversions of `{}`.\n\n#[allow(unused_imports)]\nuse ferroui_capi::shim::{{self, FerroHandle, FerroStatus}};\n#[allow(unused_imports)]\nuse std::ffi::c_char;\n",
            area.krate
        );
        // The enumerations: constants in the header, conversions in Rust.
        let has_enums = self
            .types
            .enums
            .values()
            .any(|(owner, _, _)| owner == area.name);
        let enum_allow = if has_enums {
            ""
        } else {
            "    #[allow(unused_imports)]\n"
        };
        let _ = writeln!(rust, "/// The conversions of the enumerations of the area between their members and `int32_t`.\npub mod enums {{\n{enum_allow}    use ferroui_capi::shim::{{self, Outcome}};\n");
        for (path, (owner, name, prefix)) in &self.types.enums {
            if owner != area.name {
                continue;
            }
            let Some(&(krate, def)) = self.defs.get(path) else {
                continue;
            };
            let found = self.workspace.def(krate, def);
            let Some(Item::Enum(declared)) = self.workspace.crates[krate].code.modules
                [found.module]
                .items
                .get(found.item)
            else {
                continue;
            };
            let Some(values) = enum_values(declared) else {
                continue;
            };
            let non_exhaustive = has_attribute(&declared.attrs, "non_exhaustive");
            let _ = writeln!(header, "/* The members of `{path}`. */");
            for (variant, value) in &values {
                let _ = writeln!(
                    header,
                    "#define {prefix}_{} {value}",
                    snake(variant).to_uppercase()
                );
            }
            let _ = writeln!(header);
            if let Some(bits) = crate::code::flags_bits(declared) {
                let _ = writeln!(rust, "    /// The flags of `{path}` with the bits `value`.\n    pub fn {name}_from(value: i32) -> Outcome<::{path}> {{\n        Ok(::{path}::from_bits_retain(value as {bits}))\n    }}\n\n    /// The bits of the flags of `{path}`.\n    pub fn {name}_to(value: ::{path}) -> i32 {{\n        value.bits() as i32\n    }}\n");
                continue;
            }
            let _ = writeln!(rust, "    /// The member of `{path}` with the value `value`.\n    pub fn {name}_from(value: i32) -> Outcome<::{path}> {{\n        match value {{");
            for (variant, value) in &values {
                let _ = writeln!(
                    rust,
                    "            {value} => Ok(::{path}::{}),",
                    rust_ident(variant)
                );
            }
            let _ = writeln!(
                rust,
                "            _ => Err(shim::fault(shim::FERRO_INVALID_ARGUMENT, \"the value is not a member of the enumeration\")),\n        }}\n    }}\n"
            );
            let _ = writeln!(rust, "    /// The value of a member of `{path}`.\n    pub fn {name}_to(value: ::{path}) -> i32 {{\n        match value {{");
            for (variant, value) in &values {
                let _ = writeln!(
                    rust,
                    "            ::{path}::{} => {value},",
                    rust_ident(variant)
                );
            }
            if non_exhaustive {
                let _ = writeln!(rust, "            _ => -1,");
            }
            let _ = writeln!(rust, "        }}\n    }}\n");
        }
        if let Some(theme_upper) = match area.name {
            "themes-fluent" => Some("FLUENT"),
            "themes-macos" => Some("MACOS"),
            "themes-material" => Some("MATERIAL"),
            "themes-winui" => Some("WINUI"),
            _ => None,
        } {
            let _ = writeln!(
                header,
                "/* ABI-1 compatibility aliases for `ferroui_controls::DensityStyle` (#1330). */\n#define FERRO_THEMES_{theme_upper}_DENSITY_STYLE_NORMAL 0\n#define FERRO_THEMES_{theme_upper}_DENSITY_STYLE_COMPACT 1\n"
            );
        }
        let _ = writeln!(rust, "}}\n");
        // The C structs, each after the structs it holds.
        let mut order: Vec<String> = Vec::new();
        self.plan_form.set(PlanForm::Value);
        let mut pending: Vec<String> = self
            .types
            .structs
            .iter()
            .chain(&self.types.by_value)
            .filter(|(_, (owner, _))| owner == area.name)
            .map(|(path, _)| path.clone())
            .collect();
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|path| {
                let ready = struct_fields(self.workspace, path).is_some_and(|fields| {
                    fields.iter().all(|(_, shape)| match shape {
                        Shape::Struct(inner) => {
                            order.contains(inner)
                                || self
                                    .types
                                    .structs
                                    .get(inner)
                                    .or_else(|| self.types.by_value.get(inner))
                                    .is_some_and(|(owner, _)| owner != area.name)
                        }
                        _ => true,
                    })
                });
                if ready {
                    order.push(path.clone());
                }
                !ready
            });
            if pending.len() == before {
                break;
            }
        }
        for path in &order {
            let Some((_, name)) = self.types.structs.get(path).or_else(|| self.types.by_value.get(path)) else {
                continue;
            };
            let access = self.types.access.get(path);
            let Some(fields) = struct_fields(self.workspace, path) else {
                continue;
            };
            let tuple = fields
                .first()
                .is_some_and(|(field, _)| field.chars().all(|ch| ch.is_ascii_digit()));
            let _ = writeln!(
                header,
                "/* `{path}` as a C struct. */\ntypedef struct {name} {{"
            );
            let _ = writeln!(rust, "/// `{path}` as a C struct.\n#[repr(C)]\n#[derive(Clone, Copy, Debug, PartialEq)]\npub struct {name} {{");
            let mut into = Vec::new();
            let mut from = Vec::new();
            for (place, (field, shape)) in fields.iter().enumerate() {
                let c_field = if tuple {
                    format!("field{field}")
                } else {
                    field_name(field)
                };
                let rust_field = if tuple {
                    field.clone()
                } else if let Some(access) = access {
                    format!("{}()", rust_ident(&access.read[place]))
                } else {
                    rust_ident(field)
                };
                let (rust_ty, c_ty, c_suffix, to_rust, to_c) = match shape {
                    Shape::Prim(kind) => {
                        let ty = prim(kind).unwrap_or_else(|| ctype("i64", "int64_t"));
                        let (to_rust, to_c) = match *kind {
                            "usize" => (
                                format!("shim::index(self.{c_field})?"),
                                format!("shim::count(value.{rust_field})"),
                            ),
                            "isize" => (
                                format!("shim::signed_index(self.{c_field})?"),
                                format!("value.{rust_field} as i64"),
                            ),
                            "char" => (
                                format!("shim::character(self.{c_field})?"),
                                format!("u32::from(value.{rust_field})"),
                            ),
                            _ => (format!("self.{c_field}"), format!("value.{rust_field}")),
                        };
                        (ty.rust, ty.c, String::new(), to_rust, to_c)
                    }
                    Shape::Enum(inner) => {
                        let (from_fn, to_fn) =
                            self.enum_conversion(inner, area.name).unwrap_or_default();
                        (
                            "i32".to_string(),
                            "int32_t".to_string(),
                            String::new(),
                            format!("{from_fn}(self.{c_field})?"),
                            format!("{to_fn}(value.{rust_field})"),
                        )
                    }
                    Shape::Struct(inner) => {
                        let (mirror, c_name) = self.mirror(inner, area.name).unwrap_or_default();
                        (
                            mirror.clone(),
                            c_name,
                            String::new(),
                            format!("self.{c_field}.into_rust()?"),
                            format!("{mirror}::from_rust(&value.{rust_field})"),
                        )
                    }
                    array @ Shape::Array(..) => {
                        let Some((rust_ty, c_ty, dimensions)) = array_form(array) else {
                            continue;
                        };
                        (
                            rust_ty,
                            c_ty,
                            dimensions,
                            format!("self.{c_field}"),
                            format!("value.{rust_field}"),
                        )
                    }
                    _ => continue,
                };
                let _ = writeln!(header, "    {c_ty} {c_field}{c_suffix};");
                let _ = writeln!(rust, "    pub {c_field}: {rust_ty},");
                into.push((rust_field.clone(), to_rust));
                from.push((c_field.clone(), to_c));
            }
            let _ = writeln!(header, "}} {name};\n");
            let _ = writeln!(rust, "}}\n");
            let construct = if let Some(access) = access {
                let values: Vec<String> = access.order.iter().map(|&place| into[place].1.clone()).collect();
                format!("::{path}::{}({})", access.make, values.join(", "))
            } else if tuple {
                format!(
                    "::{path}({})",
                    into.iter()
                        .map(|(_, value)| value.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                format!(
                    "::{path} {{ {} }}",
                    into.iter()
                        .map(|(field, value)| format!("{field}: {value}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            let _ = writeln!(
                rust,
                "impl {name} {{\n    /// The struct of the framework.\n    pub fn into_rust(self) -> shim::Outcome<::{path}> {{\n        Ok({construct})\n    }}\n\n    /// The C struct of a struct of the framework.\n    pub fn from_rust(value: &::{path}) -> Self {{\n        Self {{ {} }}\n    }}\n}}\n",
                from.iter().map(|(field, value)| format!("{field}: {value}")).collect::<Vec<_>>().join(", ")
            );
        }
        self.plan_form.set(PlanForm::Default);
        // The functions.
        let _ = writeln!(header, "#ifdef __cplusplus\nextern \"C\" {{\n#endif\n");
        for shim in shims {
            let doc = doc_lines(&shim.doc);
            let thread = shim.thread;
            for line in &doc {
                let _ = writeln!(header, "// {line}");
            }
            if !doc.is_empty() {
                let _ = writeln!(header, "//");
            }
            let _ = writeln!(
                header,
                "// Calls `{}`. Returns FERRO_OK, or a negative status with the message in\n// ferro_last_error(). {thread}",
                shim.rust_path
            );
            let params: Vec<String> = shim.params.iter().map(c_declaration).collect();
            let _ = writeln!(
                header,
                "FerroStatus {}({});\n",
                shim.c_name,
                if params.is_empty() {
                    "void".to_string()
                } else {
                    params.join(", ")
                }
            );
            let _ = writeln!(
                rust,
                "/// Calls `{}` (generated; see `include/ferroui_{area_c}.h`). {thread}",
                shim.rust_path
            );
            let _ = writeln!(rust, "#[no_mangle]");
            let rust_params: Vec<String> = shim
                .params
                .iter()
                .map(|param| format!("{}: {}", param.name, param.ty.rust))
                .collect();
            let _ = writeln!(
                rust,
                "pub {}extern \"C\" fn {}({}) -> FerroStatus {{\n    shim::run(|| {{",
                if shim.is_unsafe { "unsafe " } else { "" },
                shim.c_name,
                rust_params.join(", ")
            );
            for line in &shim.body {
                let _ = writeln!(rust, "        {line}");
            }
            let _ = writeln!(rust, "        Ok(())\n    }})\n}}\n");
        }
        if let Some(c_guard) = target_c_guard(area.name) {
            let _ = writeln!(
                header,
                "#ifdef __cplusplus\n}}\n#endif\n\n#endif /* {c_guard} */\n\n#endif /* {guard} */"
            );
        } else {
            let _ = writeln!(
                header,
                "#ifdef __cplusplus\n}}\n#endif\n\n#endif /* {guard} */"
            );
        }
        // The tests: every function, called without valid arguments, fails with a status and
        // never unwinds.
        let test_use = match area.module {
            Some(m) => format!("use crate::{m}::*;"),
            None => "use crate::*;".to_string(),
        };
        let mut tests = String::new();
        let _ = writeln!(
            tests,
            "// @generated by ferroui-capi-gen from the API model: do not edit.\n//! Every generated function, called with zeros, NULL and the handle 0, returns a status and\n//! never unwinds: a function that needs a handle, the UI thread or an out-parameter fails.\n\n#[allow(unused_imports)]\n{test_use}\n#[allow(unused_imports)]\nuse ferroui_capi::shim::FerroStatus;\n\n/// A C struct with every field zero: a valid value of every C struct the area generates.\n#[allow(dead_code)]\nfn zeroed<T: Copy>() -> T {{\n    // SAFETY: the C structs of the area hold numbers, booleans and C structs of numbers, for\n    // which zero bytes are a value.\n    unsafe {{ std::mem::zeroed() }}\n}}\n"
        );
        for (chunk, group) in shims.chunks(64).enumerate() {
            let _ = writeln!(tests, "#[test]\nfn generated_functions_{chunk}() {{");
            for shim in group {
                let arguments: Vec<String> =
                    shim.params.iter().map(|param| param.zero.clone()).collect();
                let call = format!("{}({})", shim.c_name, arguments.join(", "));
                let call = if shim.is_unsafe {
                    format!("unsafe {{ {call} }}")
                } else {
                    call
                };
                if shim.fails_without_arguments {
                    let _ = writeln!(tests, "    assert!({call} < 0, \"{}\");", shim.c_name);
                } else {
                    let _ = writeln!(
                        tests,
                        "    let status: FerroStatus = {call};\n    assert!(status <= 0, \"{}\");",
                        shim.c_name
                    );
                }
            }
            let _ = writeln!(tests, "}}\n");
        }
        let (rust_file, tests_file) = match area.module {
            Some(m) => (
                format!("{}/generated/{m}.rs", area.dir),
                format!("{}/generated/{m}_tests.rs", area.dir),
            ),
            None => (
                format!("{}/generated.rs", area.dir),
                format!("{}/generated_tests.rs", area.dir),
            ),
        };
        vec![
            (rust_file, rust),
            (tests_file, tests),
            (
                format!("{}/include/ferroui_{area_c}.h", area.dir),
                header,
            ),
        ]
    }
}

/// The C declaration of a parameter: `type name`, or `ret (*name)(args)` for a function pointer.
fn c_declaration(param: &CParam) -> String {
    if param.ty.c.contains("(*)") {
        param.ty.c.replacen("(*)", &format!("(*{})", param.name), 1)
    } else {
        format!("{} {}", param.ty.c, param.name)
    }
}

/// A Rust identifier for a name (`r#type` for a keyword).
fn rust_ident(name: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn",
        "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
        "return", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
        "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro",
        "override", "priv", "typeof", "unsized", "virtual", "yield", "try", "gen",
    ];
    if KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

/// Functions the generator never calls, with the reason: the framework checks that only the code
/// it names calls them.
const KEPT_BY_THE_FRAMEWORK: &[(&str, &str)] = &[
    ("::PopupRoot::new", "popup hosts are created only by the popups that own them (the CREATES table of popup_hosts.rs)"),
    (
        "::PopupRoot::new_with_resolver",
        "popup hosts are created only by the popups that own them (the CREATES table of popup_hosts.rs)",
    ),
    ("::OverlayPopupHost::new", "popup hosts are created only by the popups that own them (the CREATES table of popup_hosts.rs)"),
    ("::create_popup_host", "popup hosts are created only by the popups that own them (the CREATES table of popup_hosts.rs)"),
];

/// The keywords of C.
const C_KEYWORDS: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else",
    "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register",
    "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef",
    "union", "unsigned", "void", "volatile", "while", "bool", "true", "false",
];

/// The name of a field of a C struct (a keyword of C or Rust gets an underscore).
fn field_name(name: &str) -> String {
    if C_KEYWORDS.contains(&name) || rust_ident(name) != name {
        format!("{name}_")
    } else {
        name.to_string()
    }
}

/// The documentation as comment lines (Markdown kept, blank lines between paragraphs).
fn doc_lines(doc: &str) -> Vec<String> {
    doc.lines()
        .map(|line| line.trim_end().replace("*/", "* /"))
        .collect()
}

/// The generated functions as JSON for the main file of the model (`areas`).
pub fn areas_json(generated: &Generated) -> Json {
    Json::Array(
        AREAS
            .iter()
            .map(|area| {
                let functions: Vec<String> = generated
                    .functions
                    .iter()
                    .filter(|(owner, _, _)| owner == area.name)
                    .map(|(_, name, _)| name.clone())
                    .collect();
                let structs: Vec<String> = generated
                    .structs
                    .iter()
                    .filter(|(owner, _, _)| owner == area.name)
                    .map(|(_, name, _)| name.clone())
                    .collect();
                Json::object()
                    .with("name", area.name)
                    .with("crate", area.package)
                    .with("dir", area.dir)
                    .with_some("crate_feature", area.crate_feature.map(str::to_string))
                    .with("framework_crate", area.krate)
                    .with("feature", format!("area-{}", area.name))
                    .with("header", format!("ferroui_{}.h", area_c_name(area.name)))
                    .with(
                        "uses",
                        area.uses
                            .iter()
                            .map(|used| used.to_string())
                            .collect::<Vec<_>>(),
                    )
                    .with("structs", structs)
                    .with("functions", functions)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_snake_case_words() {
        assert_eq!(snake("AutoCompleteBox"), "auto_complete_box");
        assert_eq!(snake("UTF8Text"), "utf8_text");
        assert_eq!(snake("is_pressed"), "is_pressed");
        assert_eq!(pascal("controls"), "Controls");
    }

    #[test]
    fn reserved_names_get_an_underscore() {
        let mut used = HashSet::new();
        assert_eq!(safe_name("default", &mut used), "default_");
        assert_eq!(safe_name("value", &mut used), "value");
        assert_eq!(safe_name("value", &mut used), "value_");
        assert_eq!(safe_name("_unused", &mut used), "unused");
    }

    #[test]
    fn text_arguments_keep_one_copy_at_most() {
        assert_eq!(Generator::text_argument("&str", "name").unwrap(), "name");
        assert_eq!(
            Generator::text_argument("String", "name").unwrap(),
            "name.to_owned()"
        );
        assert_eq!(
            Generator::text_argument("impl Into<String>", "name").unwrap(),
            "name"
        );
        assert!(Generator::text_argument("PathBuf", "name").is_none());
    }
}
