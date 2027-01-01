//! ferroui-controls-presentation

// The markup of other crates and the compiled markup of this one name the types of this crate by
// the name of the crate.
extern crate self as ferroui_controls_presentation;

// `compiled_xaml` (the compiled markup of the theme documents) and `compiled_markup` (the loader
// table of the crate and `register()`), which the build script generates.
ferroui_markup_xaml::include_compiled_xaml!();

#[cfg(any(test, feature = "document-assets"))]
mod assets;
mod automation;
mod canvas;
mod clipboard;
mod commands;
mod editor;
mod export;
mod flyouts;
mod outline;
mod panes;
mod print;
mod register_types;
mod ruler;
mod rust_paths;
mod search;
mod session;
mod show;
mod slide_editor;
mod slide_list;
mod slide_view;
mod surface;
#[cfg(test)]
mod tests;
mod themes;
mod util;

pub use canvas::{EditorTool, NodeCommand, SlideCanvas, SlideOverlay};
pub use clipboard::PasteOption;
pub use commands::EditorCommand;
pub use editor::{
    ChartStatus, DiagramStatus, EditorPane, EditorRequest, EditorStatus, EditorView, EquationStatus, PresentationEditor,
};
pub use export::ExportOptions;
pub use flyouts::{slide_tile, EditorFlyout, FlyoutChoices, FlyoutRow};
pub use outline::OutlineView;
pub use ferroui_controls_office::{GradientBar, StopChange};
pub use print::{PresentationPrintOptions, PrintLayout};
pub use register_types::{register_classes, register_types, ASSEMBLY};
pub use ruler::SlideRuler;
pub use search::PresentationSearchBar;
pub use session::{PresentationSession, SessionChange, ViewOptions};
#[cfg(feature = "media")]
pub use show::MediaElementPlayers;
pub use show::{
    InkStroke, OpenPlayer, PresenterView, ShowChange, ShowInkLayer, ShowMedia, ShowMediaFile, ShowPlayer, ShowPreview,
    ShowSession, ShowSurface, ShowTool, SlideShowView,
};
pub use slide_editor::{SlideEditor, MAX_ZOOM_FACTOR, MIN_ZOOM_FACTOR};
pub use slide_list::{SlideList, SlideListItem, SlideListPanel, SlideSectionHeader};
pub use slide_view::SlideView;
pub use surface::{SlideLayer, SlideSurface};
pub use themes::{
    PresentationFluentTheme, PresentationMacOSTheme, PresentationMaterialTheme, PresentationSimpleTheme,
    PresentationWinUITheme,
};
