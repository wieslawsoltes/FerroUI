//! The generated C ABI of the FerroUI framework crates (Wave 3, #2101): pay-for-use opt-in
//! areas for System, Splat, DI, Reactive, DynamicData, ReactiveUI, Behaviors, Markup, View,
//! Themes, Motion, Diagnostics, DevTools, Dialogs, SVG, Fonts, HotReload, TextMate, Pretext,
//! ProTranslate, Inspect, and MCP.
//!
//! Every framework crate sits behind its own Cargo feature (`default = []`), so applications
//! that do not select a framework area pay +0 bytes.

#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]

#[cfg(feature = "system-core")]
#[path = "generated/system_core.rs"]
pub mod system_core;
#[cfg(feature = "splat")]
#[path = "generated/splat.rs"]
pub mod splat;
#[cfg(feature = "dependency-injection")]
#[path = "generated/dependency_injection.rs"]
pub mod dependency_injection;
#[cfg(feature = "reactive")]
#[path = "generated/reactive.rs"]
pub mod reactive;
#[cfg(feature = "dynamic-data")]
#[path = "generated/dynamic_data.rs"]
pub mod dynamic_data;
#[cfg(feature = "reactiveui")]
#[path = "generated/reactiveui.rs"]
pub mod reactiveui;
#[cfg(feature = "static-view-locator")]
#[path = "generated/static_view_locator.rs"]
pub mod static_view_locator;
#[cfg(feature = "markup-syntax")]
#[path = "generated/markup_syntax.rs"]
pub mod markup_syntax;
#[cfg(feature = "markup")]
#[path = "generated/markup.rs"]
pub mod markup;
#[cfg(feature = "markup-xaml")]
#[path = "generated/markup_xaml.rs"]
pub mod markup_xaml;
#[cfg(feature = "reload-protocol")]
#[path = "generated/reload_protocol.rs"]
pub mod reload_protocol;
#[cfg(feature = "markup-xaml-loader")]
#[path = "generated/markup_xaml_loader.rs"]
pub mod markup_xaml_loader;
#[cfg(feature = "markup-xaml-winui")]
#[path = "generated/markup_xaml_winui.rs"]
pub mod markup_xaml_winui;
#[cfg(feature = "xaml-interactivity")]
#[path = "generated/xaml_interactivity.rs"]
pub mod xaml_interactivity;
#[cfg(feature = "xaml-behaviors-animations")]
#[path = "generated/xaml_behaviors_animations.rs"]
pub mod xaml_behaviors_animations;
#[cfg(feature = "xaml-interactions")]
#[path = "generated/xaml_interactions.rs"]
pub mod xaml_interactions;
#[cfg(feature = "xaml-interactions-custom")]
#[path = "generated/xaml_interactions_custom.rs"]
pub mod xaml_interactions_custom;
#[cfg(feature = "xaml-interactions-draganddrop")]
#[path = "generated/xaml_interactions_draganddrop.rs"]
pub mod xaml_interactions_draganddrop;
#[cfg(feature = "xaml-interactions-draggable")]
#[path = "generated/xaml_interactions_draggable.rs"]
pub mod xaml_interactions_draggable;
#[cfg(feature = "xaml-interactions-events")]
#[path = "generated/xaml_interactions_events.rs"]
pub mod xaml_interactions_events;
#[cfg(feature = "xaml-interactions-reactiveui")]
#[path = "generated/xaml_interactions_reactiveui.rs"]
pub mod xaml_interactions_reactiveui;
#[cfg(feature = "xaml-interactions-responsive")]
#[path = "generated/xaml_interactions_responsive.rs"]
pub mod xaml_interactions_responsive;
#[cfg(feature = "xaml-behaviors")]
#[path = "generated/xaml_behaviors.rs"]
pub mod xaml_behaviors;
#[cfg(feature = "view-syntax")]
#[path = "generated/view_syntax.rs"]
pub mod view_syntax;
#[cfg(feature = "view")]
#[path = "generated/view.rs"]
pub mod view;
#[cfg(feature = "dialogs")]
#[path = "generated/dialogs.rs"]
pub mod dialogs;
#[cfg(feature = "themes-simple")]
#[path = "generated/themes_simple.rs"]
pub mod themes_simple;
#[cfg(feature = "themes-fluent")]
#[path = "generated/themes_fluent.rs"]
pub mod themes_fluent;
#[cfg(feature = "themes-winui")]
#[path = "generated/themes_winui.rs"]
pub mod themes_winui;
#[cfg(feature = "themes-material")]
#[path = "generated/themes_material.rs"]
pub mod themes_material;
#[cfg(feature = "themes-macos")]
#[path = "generated/themes_macos.rs"]
pub mod themes_macos;
#[cfg(feature = "motion")]
#[path = "generated/motion.rs"]
pub mod motion;
#[cfg(feature = "physics")]
#[path = "generated/physics.rs"]
pub mod physics;
#[cfg(feature = "nodegraph")]
#[path = "generated/nodegraph.rs"]
pub mod nodegraph;
#[cfg(feature = "inspect")]
#[path = "generated/inspect.rs"]
pub mod inspect;
#[cfg(feature = "diagnostics")]
#[path = "generated/diagnostics.rs"]
pub mod diagnostics;
#[cfg(feature = "devtools")]
#[path = "generated/devtools.rs"]
pub mod devtools;
#[cfg(feature = "svg")]
#[path = "generated/svg.rs"]
pub mod svg;
#[cfg(feature = "fonts-inter")]
#[path = "generated/fonts_inter.rs"]
pub mod fonts_inter;
#[cfg(feature = "fonts-web-core")]
#[path = "generated/fonts_web_core.rs"]
pub mod fonts_web_core;
#[cfg(feature = "fonts-web")]
#[path = "generated/fonts_web.rs"]
pub mod fonts_web;
#[cfg(feature = "hot-patch")]
#[path = "generated/hot_patch.rs"]
pub mod hot_patch;
#[cfg(feature = "hot-reload")]
#[path = "generated/hot_reload.rs"]
pub mod hot_reload;
#[cfg(feature = "textmate-grammars")]
#[path = "generated/textmate_grammars.rs"]
pub mod textmate_grammars;
#[cfg(feature = "textmate")]
#[path = "generated/textmate.rs"]
pub mod textmate;
#[cfg(feature = "pretext")]
#[path = "generated/pretext.rs"]
pub mod pretext;
#[cfg(feature = "protranslate-core")]
#[path = "generated/protranslate_core.rs"]
pub mod protranslate_core;
#[cfg(feature = "protranslate-formats")]
#[path = "generated/protranslate_formats.rs"]
pub mod protranslate_formats;
#[cfg(feature = "protranslate")]
#[path = "generated/protranslate.rs"]
pub mod protranslate;
#[cfg(feature = "protranslate-studio")]
#[path = "generated/protranslate_studio.rs"]
pub mod protranslate_studio;
#[cfg(feature = "mcp")]
#[path = "generated/mcp.rs"]
pub mod mcp;

#[cfg(all(test, feature = "system-core"))]
#[path = "generated/system_core_tests.rs"]
mod system_core_tests;
#[cfg(all(test, feature = "splat"))]
#[path = "generated/splat_tests.rs"]
mod splat_tests;
#[cfg(all(test, feature = "dependency-injection"))]
#[path = "generated/dependency_injection_tests.rs"]
mod dependency_injection_tests;
#[cfg(all(test, feature = "reactive"))]
#[path = "generated/reactive_tests.rs"]
mod reactive_tests;
#[cfg(all(test, feature = "dynamic-data"))]
#[path = "generated/dynamic_data_tests.rs"]
mod dynamic_data_tests;
#[cfg(all(test, feature = "reactiveui"))]
#[path = "generated/reactiveui_tests.rs"]
mod reactiveui_tests;
#[cfg(all(test, feature = "static-view-locator"))]
#[path = "generated/static_view_locator_tests.rs"]
mod static_view_locator_tests;
#[cfg(all(test, feature = "markup-syntax"))]
#[path = "generated/markup_syntax_tests.rs"]
mod markup_syntax_tests;
#[cfg(all(test, feature = "markup"))]
#[path = "generated/markup_tests.rs"]
mod markup_tests;
#[cfg(all(test, feature = "markup-xaml"))]
#[path = "generated/markup_xaml_tests.rs"]
mod markup_xaml_tests;
#[cfg(all(test, feature = "reload-protocol"))]
#[path = "generated/reload_protocol_tests.rs"]
mod reload_protocol_tests;
#[cfg(all(test, feature = "markup-xaml-loader"))]
#[path = "generated/markup_xaml_loader_tests.rs"]
mod markup_xaml_loader_tests;
#[cfg(all(test, feature = "markup-xaml-winui"))]
#[path = "generated/markup_xaml_winui_tests.rs"]
mod markup_xaml_winui_tests;
#[cfg(all(test, feature = "xaml-interactivity"))]
#[path = "generated/xaml_interactivity_tests.rs"]
mod xaml_interactivity_tests;
#[cfg(all(test, feature = "xaml-behaviors-animations"))]
#[path = "generated/xaml_behaviors_animations_tests.rs"]
mod xaml_behaviors_animations_tests;
#[cfg(all(test, feature = "xaml-interactions"))]
#[path = "generated/xaml_interactions_tests.rs"]
mod xaml_interactions_tests;
#[cfg(all(test, feature = "xaml-interactions-custom"))]
#[path = "generated/xaml_interactions_custom_tests.rs"]
mod xaml_interactions_custom_tests;
#[cfg(all(test, feature = "xaml-interactions-draganddrop"))]
#[path = "generated/xaml_interactions_draganddrop_tests.rs"]
mod xaml_interactions_draganddrop_tests;
#[cfg(all(test, feature = "xaml-interactions-draggable"))]
#[path = "generated/xaml_interactions_draggable_tests.rs"]
mod xaml_interactions_draggable_tests;
#[cfg(all(test, feature = "xaml-interactions-events"))]
#[path = "generated/xaml_interactions_events_tests.rs"]
mod xaml_interactions_events_tests;
#[cfg(all(test, feature = "xaml-interactions-reactiveui"))]
#[path = "generated/xaml_interactions_reactiveui_tests.rs"]
mod xaml_interactions_reactiveui_tests;
#[cfg(all(test, feature = "xaml-interactions-responsive"))]
#[path = "generated/xaml_interactions_responsive_tests.rs"]
mod xaml_interactions_responsive_tests;
#[cfg(all(test, feature = "xaml-behaviors"))]
#[path = "generated/xaml_behaviors_tests.rs"]
mod xaml_behaviors_tests;
#[cfg(all(test, feature = "view-syntax"))]
#[path = "generated/view_syntax_tests.rs"]
mod view_syntax_tests;
#[cfg(all(test, feature = "view"))]
#[path = "generated/view_tests.rs"]
mod view_tests;
#[cfg(all(test, feature = "dialogs"))]
#[path = "generated/dialogs_tests.rs"]
mod dialogs_tests;
#[cfg(all(test, feature = "themes-simple"))]
#[path = "generated/themes_simple_tests.rs"]
mod themes_simple_tests;
#[cfg(all(test, feature = "themes-fluent"))]
#[path = "generated/themes_fluent_tests.rs"]
mod themes_fluent_tests;
#[cfg(all(test, feature = "themes-winui"))]
#[path = "generated/themes_winui_tests.rs"]
mod themes_winui_tests;
#[cfg(all(test, feature = "themes-material"))]
#[path = "generated/themes_material_tests.rs"]
mod themes_material_tests;
#[cfg(all(test, feature = "themes-macos"))]
#[path = "generated/themes_macos_tests.rs"]
mod themes_macos_tests;
#[cfg(all(test, feature = "motion"))]
#[path = "generated/motion_tests.rs"]
mod motion_tests;
#[cfg(all(test, feature = "physics"))]
#[path = "generated/physics_tests.rs"]
mod physics_tests;
#[cfg(all(test, feature = "nodegraph"))]
#[path = "generated/nodegraph_tests.rs"]
mod nodegraph_tests;
#[cfg(all(test, feature = "inspect"))]
#[path = "generated/inspect_tests.rs"]
mod inspect_tests;
#[cfg(all(test, feature = "diagnostics"))]
#[path = "generated/diagnostics_tests.rs"]
mod diagnostics_tests;
#[cfg(all(test, feature = "devtools"))]
#[path = "generated/devtools_tests.rs"]
mod devtools_tests;
#[cfg(all(test, feature = "svg"))]
#[path = "generated/svg_tests.rs"]
mod svg_tests;
#[cfg(all(test, feature = "fonts-inter"))]
#[path = "generated/fonts_inter_tests.rs"]
mod fonts_inter_tests;
#[cfg(all(test, feature = "fonts-web-core"))]
#[path = "generated/fonts_web_core_tests.rs"]
mod fonts_web_core_tests;
#[cfg(all(test, feature = "fonts-web"))]
#[path = "generated/fonts_web_tests.rs"]
mod fonts_web_tests;
#[cfg(all(test, feature = "hot-patch"))]
#[path = "generated/hot_patch_tests.rs"]
mod hot_patch_tests;
#[cfg(all(test, feature = "hot-reload"))]
#[path = "generated/hot_reload_tests.rs"]
mod hot_reload_tests;
#[cfg(all(test, feature = "textmate-grammars"))]
#[path = "generated/textmate_grammars_tests.rs"]
mod textmate_grammars_tests;
#[cfg(all(test, feature = "textmate"))]
#[path = "generated/textmate_tests.rs"]
mod textmate_tests;
#[cfg(all(test, feature = "pretext"))]
#[path = "generated/pretext_tests.rs"]
mod pretext_tests;
#[cfg(all(test, feature = "protranslate-core"))]
#[path = "generated/protranslate_core_tests.rs"]
mod protranslate_core_tests;
#[cfg(all(test, feature = "protranslate-formats"))]
#[path = "generated/protranslate_formats_tests.rs"]
mod protranslate_formats_tests;
#[cfg(all(test, feature = "protranslate"))]
#[path = "generated/protranslate_tests.rs"]
mod protranslate_tests;
#[cfg(all(test, feature = "protranslate-studio"))]
#[path = "generated/protranslate_studio_tests.rs"]
mod protranslate_studio_tests;
#[cfg(all(test, feature = "mcp"))]
#[path = "generated/mcp_tests.rs"]
mod mcp_tests;

#[cfg(test)]
mod tests;
