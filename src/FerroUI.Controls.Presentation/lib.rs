//! Controls that show, edit and present PowerPoint presentations.
//!
//! - [`PresentationSession`]: a presentation that is open, which all controls of a window share. It
//!   holds the [`Editor`](ferroui_presentation::edit::Editor) and tells what an edit changed.
//! - [`PresentationEditor`]: the whole editor with the list of slides, the slide, its notes and the
//!   panes. It runs each [`EditorCommand`] and makes each [`EditorFlyout`], so that an application
//!   only needs buttons for them: a ribbon, a tool bar or menus.
//! - [`SlideEditor`], [`SlideCanvas`], [`SlideList`], [`OutlineView`] and [`SlideRuler`]: the parts of
//!   the editor, for an application that puts them together in another way.
//! - [`ShowSession`], [`SlideShowView`] and [`PresenterView`]: the slide show with its animations and
//!   transitions, and the view of the speaker.
//! - [`SlideView`]: a slide as a picture that is only shown.
//! - `PresentationMacros`, with the feature `macros`: runs the macros of the presentations, which see
//!   them as those of PowerPoint do.
//! - [`ExportOptions`] and [`PresentationPrintOptions`]: PDF files and pictures, and what is printed.
//!
//! ```no_run
//! use ferroui_controls_presentation::{PresentationEditor, PresentationSession};
//! use ferroui_presentation::model::Presentation;
//!
//! let data = std::fs::read("deck.pptx").unwrap();
//! let session = PresentationSession::new(Presentation::open(data).unwrap());
//! let editor = PresentationEditor::new();
//! editor.set_session(Some(&session));
//! ```
//!
//! The application adds [`PresentationFluentTheme`], or the theme that goes with its own, to its
//! styles. Wrong words are marked when it registered a
//! [spell checker](ferroui_base::platform::register_spell_checker).

// The markup of other crates and the compiled markup of this one name the types of this crate by
// the name of the crate.
extern crate self as ferroui_controls_presentation;

// `compiled_xaml` (the compiled markup of the theme documents) and `compiled_markup` (the loader
// table of the crate and `register()`), which the build script generates. It clones literals that
// could be copied; the rest of the crate stays checked.
#[allow(clippy::clone_on_copy)]
mod generated {
    ferroui_markup_xaml::include_compiled_xaml!();
}
#[doc(hidden)]
pub use generated::*;

#[cfg(any(test, feature = "document-assets"))]
mod assets;
mod automation;
mod canvas;
mod clipboard;
mod commands;
mod editor;
mod export;
mod film;
mod flyouts;
#[cfg(feature = "macros")]
mod macros;
mod objects;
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
mod spelling;
mod surface;
#[cfg(test)]
mod tests;
mod themes;
mod util;

pub use canvas::{EditorTool, NodeCommand, SlideCanvas, SlideOverlay};
pub use clipboard::PasteOption;
pub use commands::EditorCommand;
pub use editor::{
    ChartStatus, DiagramStatus, EditorPane, EditorRequest, EditorStatus, EditorView, EquationStatus, FormatSection,
    MediaStatus, PresentationEditor, Protection,
};
pub use export::{ExportOptions, PictureFormat};
pub use ferroui_controls_office::{GradientBar, StopChange};
pub use film::{FilmExport, FilmFormat, FilmWriter};
pub use flyouts::{slide_tile, EditorFlyout, FlyoutChoices, FlyoutRow};
#[cfg(feature = "macros")]
pub use macros::{PresentationApplication, PresentationMacros};
pub use objects::{ObjectEditor, ObjectFile, ObjectHost, ObjectPicture};
pub use outline::OutlineView;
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
pub use spelling::{Misspelling, NextMisspelling};
pub use surface::{SlideLayer, SlideSurface};
pub use themes::{
    PresentationFluentTheme, PresentationMacOSTheme, PresentationMaterialTheme, PresentationSimpleTheme,
    PresentationWinUITheme,
};
