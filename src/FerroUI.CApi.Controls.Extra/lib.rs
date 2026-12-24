//! The generated C ABI of the FerroUI control crates (Wave 2, #2100): pay-for-use opt-in areas for
//! TreeDataGrid, Repeater, ItemsView, Charts, LiveCharts, Edit, Ribbon, Media3D, Rendering3D, PDF,
//! Markdown, Inking, ColorPicker, Media Controls and every other `ferroui-controls-*` crate.
//!
//! Each area lives behind its own Cargo feature so an application compiles and links only the
//! control crates it selects (`ferroui-capi-app`, `scripts/capi/app_library.py`); an application
//! that selects none links nothing of this crate (+0 bytes).

#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]

#[cfg(feature = "columnar")]
pub mod columnar;
#[cfg(feature = "columnar")]
pub use columnar::*;

#[cfg(feature = "treedatagrid-core")]
#[path = "generated/treedatagrid_core.rs"]
pub mod treedatagrid_core;
#[cfg(feature = "treedatagrid")]
#[path = "generated/treedatagrid.rs"]
pub mod treedatagrid;
#[cfg(feature = "repeater")]
#[path = "generated/repeater.rs"]
pub mod repeater;
#[cfg(feature = "items-view")]
#[path = "generated/items_view.rs"]
pub mod items_view;
#[cfg(feature = "charts")]
#[path = "generated/charts.rs"]
pub mod charts;
#[cfg(feature = "livecharts-core")]
#[path = "generated/livecharts_core.rs"]
pub mod livecharts_core;
#[cfg(feature = "livecharts")]
#[path = "generated/livecharts.rs"]
pub mod livecharts;
#[cfg(feature = "edit-core")]
#[path = "generated/edit_core.rs"]
pub mod edit_core;
#[cfg(feature = "edit")]
#[path = "generated/edit.rs"]
pub mod edit;
#[cfg(feature = "color-picker")]
#[path = "generated/color_picker.rs"]
pub mod color_picker;
#[cfg(feature = "context-help")]
#[path = "generated/context_help.rs"]
pub mod context_help;
#[cfg(feature = "flip-view")]
#[path = "generated/flip_view.rs"]
pub mod flip_view;
#[cfg(feature = "icons")]
#[path = "generated/icons.rs"]
pub mod icons;
#[cfg(feature = "inking")]
#[path = "generated/inking.rs"]
pub mod inking;
#[cfg(feature = "keytips")]
#[path = "generated/keytips.rs"]
pub mod keytips;
#[cfg(feature = "markdown")]
#[path = "generated/markdown.rs"]
pub mod markdown;
#[cfg(feature = "motion-controls")]
#[path = "generated/motion_controls.rs"]
pub mod motion_controls;
#[cfg(feature = "password-box")]
#[path = "generated/password_box.rs"]
pub mod password_box;
#[cfg(feature = "pdf")]
#[path = "generated/pdf.rs"]
pub mod pdf;
#[cfg(feature = "split-menu")]
#[path = "generated/split_menu.rs"]
pub mod split_menu;
#[cfg(feature = "teaching-tip")]
#[path = "generated/teaching_tip.rs"]
pub mod teaching_tip;
#[cfg(feature = "media-controls")]
#[path = "generated/media_controls.rs"]
pub mod media_controls;
#[cfg(feature = "media-camera-controls")]
#[path = "generated/media_camera_controls.rs"]
pub mod media_camera_controls;
#[cfg(feature = "media-video-controls")]
#[path = "generated/media_video_controls.rs"]
pub mod media_video_controls;
#[cfg(feature = "webview")]
#[path = "generated/webview.rs"]
pub mod webview;
#[cfg(feature = "wizard")]
#[path = "generated/wizard.rs"]
pub mod wizard;
#[cfg(feature = "render3d")]
#[path = "generated/render3d.rs"]
pub mod render3d;
#[cfg(feature = "media3d")]
#[path = "generated/media3d.rs"]
pub mod media3d;
#[cfg(feature = "ribbon-core")]
#[path = "generated/ribbon_core.rs"]
pub mod ribbon_core;
#[cfg(feature = "ribbon-platform")]
#[path = "generated/ribbon_platform.rs"]
pub mod ribbon_platform;
#[cfg(feature = "ribbon")]
#[path = "generated/ribbon.rs"]
pub mod ribbon;
#[cfg(feature = "animated-visuals")]
#[path = "generated/animated_visuals.rs"]
pub mod animated_visuals;
#[cfg(feature = "reactiveui-controls")]
#[path = "generated/reactiveui_controls.rs"]
pub mod reactiveui_controls;

#[cfg(all(test, feature = "treedatagrid-core"))]
#[path = "generated/treedatagrid_core_tests.rs"]
mod treedatagrid_core_tests;
#[cfg(all(test, feature = "treedatagrid"))]
#[path = "generated/treedatagrid_tests.rs"]
mod treedatagrid_tests;
#[cfg(all(test, feature = "repeater"))]
#[path = "generated/repeater_tests.rs"]
mod repeater_tests;
#[cfg(all(test, feature = "items-view"))]
#[path = "generated/items_view_tests.rs"]
mod items_view_tests;
#[cfg(all(test, feature = "charts"))]
#[path = "generated/charts_tests.rs"]
mod charts_tests;
#[cfg(all(test, feature = "livecharts-core"))]
#[path = "generated/livecharts_core_tests.rs"]
mod livecharts_core_tests;
#[cfg(all(test, feature = "livecharts"))]
#[path = "generated/livecharts_tests.rs"]
mod livecharts_tests;
#[cfg(all(test, feature = "edit-core"))]
#[path = "generated/edit_core_tests.rs"]
mod edit_core_tests;
#[cfg(all(test, feature = "edit"))]
#[path = "generated/edit_tests.rs"]
mod edit_tests;
#[cfg(all(test, feature = "color-picker"))]
#[path = "generated/color_picker_tests.rs"]
mod color_picker_tests;
#[cfg(all(test, feature = "context-help"))]
#[path = "generated/context_help_tests.rs"]
mod context_help_tests;
#[cfg(all(test, feature = "flip-view"))]
#[path = "generated/flip_view_tests.rs"]
mod flip_view_tests;
#[cfg(all(test, feature = "icons"))]
#[path = "generated/icons_tests.rs"]
mod icons_tests;
#[cfg(all(test, feature = "inking"))]
#[path = "generated/inking_tests.rs"]
mod inking_tests;
#[cfg(all(test, feature = "keytips"))]
#[path = "generated/keytips_tests.rs"]
mod keytips_tests;
#[cfg(all(test, feature = "markdown"))]
#[path = "generated/markdown_tests.rs"]
mod markdown_tests;
#[cfg(all(test, feature = "motion-controls"))]
#[path = "generated/motion_controls_tests.rs"]
mod motion_controls_tests;
#[cfg(all(test, feature = "password-box"))]
#[path = "generated/password_box_tests.rs"]
mod password_box_tests;
#[cfg(all(test, feature = "pdf"))]
#[path = "generated/pdf_tests.rs"]
mod pdf_tests;
#[cfg(all(test, feature = "split-menu"))]
#[path = "generated/split_menu_tests.rs"]
mod split_menu_tests;
#[cfg(all(test, feature = "teaching-tip"))]
#[path = "generated/teaching_tip_tests.rs"]
mod teaching_tip_tests;
#[cfg(all(test, feature = "media-controls"))]
#[path = "generated/media_controls_tests.rs"]
mod media_controls_tests;
#[cfg(all(test, feature = "media-camera-controls"))]
#[path = "generated/media_camera_controls_tests.rs"]
mod media_camera_controls_tests;
#[cfg(all(test, feature = "media-video-controls"))]
#[path = "generated/media_video_controls_tests.rs"]
mod media_video_controls_tests;
#[cfg(all(test, feature = "webview"))]
#[path = "generated/webview_tests.rs"]
mod webview_tests;
#[cfg(all(test, feature = "wizard"))]
#[path = "generated/wizard_tests.rs"]
mod wizard_tests;
#[cfg(all(test, feature = "render3d"))]
#[path = "generated/render3d_tests.rs"]
mod render3d_tests;
#[cfg(all(test, feature = "media3d"))]
#[path = "generated/media3d_tests.rs"]
mod media3d_tests;
#[cfg(all(test, feature = "ribbon-core"))]
#[path = "generated/ribbon_core_tests.rs"]
mod ribbon_core_tests;
#[cfg(all(test, feature = "ribbon-platform"))]
#[path = "generated/ribbon_platform_tests.rs"]
mod ribbon_platform_tests;
#[cfg(all(test, feature = "ribbon"))]
#[path = "generated/ribbon_tests.rs"]
mod ribbon_tests;
#[cfg(all(test, feature = "animated-visuals"))]
#[path = "generated/animated_visuals_tests.rs"]
mod animated_visuals_tests;
#[cfg(all(test, feature = "reactiveui-controls"))]
#[path = "generated/reactiveui_controls_tests.rs"]
mod reactiveui_controls_tests;

#[cfg(test)]
mod tests;
