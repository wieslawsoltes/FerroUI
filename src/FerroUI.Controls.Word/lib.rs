//! ferroui-controls-word

// The markup of other crates and the compiled markup of this one name the types of this crate by
// the name of the crate.
extern crate self as ferroui_controls_word;

// `compiled_xaml` (the compiled markup of the theme documents) and `compiled_markup` (the loader
// table of the crate and `register()`), which the build script generates.
ferroui_markup_xaml::include_compiled_xaml!();

#[cfg(any(test, feature = "document-assets"))]
mod assets;
mod canvas;
mod clipboard;
mod colors;
mod commands;
mod dialogs;
mod files;
mod menus;
mod register_types;
mod ruler;
mod rust_paths;
mod scene_target;
mod session;
#[cfg(test)]
mod tests;
mod themes;
mod typing;
mod word_editor;

pub use canvas::{Motion, PageView, WordCanvas, WordOverlay, WordTool};
pub use clipboard::PasteOption;
pub use commands::{CommandState, WordCommand};
pub use dialogs::WordDialog;
pub use register_types::{register_classes, register_types, ASSEMBLY};
pub use ruler::WordRuler;
pub use session::{CopiedFormat, PageFlow, SessionChange, ViewOptions, WordSession};
pub use themes::{
    WordFluentTheme, WordMacOSTheme, WordMaterialTheme, WordSimpleTheme, WordWinUITheme,
};
pub use word_editor::{WordEditor, ZoomMode, MAX_ZOOM_FACTOR, MIN_ZOOM_FACTOR};
