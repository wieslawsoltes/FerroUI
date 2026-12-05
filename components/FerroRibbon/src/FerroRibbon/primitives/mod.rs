pub(crate) mod ribbon_hidden_focus;
mod ribbon_uniform_grid_panel;
pub use ribbon_uniform_grid_panel::RibbonUniformGridPanel;
mod ribbon_tool_bar_panel;
pub use ribbon_tool_bar_panel::{RibbonToolBarOverflowItems, RibbonToolBarPanel};
mod ribbon_metrics;
pub use ribbon_metrics::{RibbonMetrics, RibbonMetricsValues};

mod ribbon_scroll_panel;
pub use ribbon_scroll_panel::{IRibbonScrollContent, RibbonScrollPanel};
mod ribbon_bitmap_element;
#[doc(hidden)]
pub use ribbon_bitmap_element::RibbonBitmapElement;
mod ribbon_image_element;
#[doc(hidden)]
pub use ribbon_image_element::RibbonImageElement;
mod ribbon_icon_presenter;
pub use ribbon_icon_presenter::RibbonIconPresenter;
pub(crate) use ribbon_icon_presenter::ribbon_symbol_icon;
#[cfg(any(not(target_arch = "wasm32"), target_os = "emscripten"))]
mod ribbon_http_images;
mod ribbon_icon_images;
#[cfg(feature = "svg-icons")]
mod ribbon_svg_images;
// Without the feature an SVG icon fails to load (#1549, item 4).
#[cfg(not(feature = "svg-icons"))]
#[path = "ribbon_svg_images_disabled.rs"]
mod ribbon_svg_images;
pub use ribbon_icon_images::RibbonImageLoadError;
mod ribbon_image_provider;
mod ribbon_image_scale;
pub use ribbon_image_provider::{
    RibbonDeferredImage, RibbonImageFuture, RibbonImageKind, RibbonImageLoadResult,
    RibbonImageProvider, observe_image_loads,
};
pub(crate) mod ribbon_item_content;
pub use ribbon_item_content::{RibbonItemContent, RibbonItemContentPart};

mod ribbon_group_items_panel;
pub use ribbon_group_items_panel::RibbonGroupItemsPanel;
mod ribbon_popup_placement;
pub use ribbon_popup_placement::RibbonPopupPlacement;
mod ribbon_groups_panel;
pub use ribbon_groups_panel::RibbonGroupsPanel;
