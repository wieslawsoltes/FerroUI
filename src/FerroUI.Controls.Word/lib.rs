//! ferroui-controls-word

// The markup of other crates and the compiled markup of this one name the types of this crate by
// the name of the crate.
extern crate self as ferroui_controls_word;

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
mod characters;
mod charts;
mod clipboard;
mod colors;
mod commands;
mod dates;
mod describe;
mod diagrams;
mod dialogs;
mod edge;
mod embedding;
mod equations;
mod exchange;
mod files;
mod flyouts;
mod languages;
mod look;
mod mailing;
mod menus;
mod mini_bar;
mod numbers;
mod panes;
mod pdf;
mod pdf_tags;
mod print;
mod register_types;
pub mod rich_text;
mod ruler;
mod rust_paths;
mod session;
mod spelling;
mod split;
#[cfg(test)]
mod tests;
mod themes;
mod typing;
mod word_editor;

pub use canvas::{Motion, PageView, WordCanvas, WordOverlay, WordPen, WordTool};
pub use clipboard::PasteOption;
pub use commands::{CommandState, WordCommand};
pub use dialogs::WordDialog;
pub use equations::equation_tiles;
pub use ferroui_word_layout::Markup;
pub use flyouts::{document_tile, FlyoutChoices, FlyoutRow, WordFlyout};
pub use numbers::{WordContext, WordNumber};
pub use panes::{PaneSide, WordPane};
pub use print::{PaperFit, WordPrintOptions};
pub use register_types::{register_classes, register_types, ASSEMBLY};
pub use ruler::WordRuler;
pub use session::{CopiedFormat, PageFlow, SessionChange, ViewOptions, WordSession, WordView};
pub use spelling::{Misspelling, NextMisspelling};
pub use themes::{
    WordFluentTheme, WordMacOSTheme, WordMaterialTheme, WordSimpleTheme, WordWinUITheme,
};
pub use word_editor::{WordEditor, ZoomMode, MAX_ZOOM_FACTOR, MIN_ZOOM_FACTOR};
