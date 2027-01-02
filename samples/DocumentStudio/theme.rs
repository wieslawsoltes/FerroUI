//! The theme of the application: that of the controls, of the ribbon and of the editor.

use ferroui_controls::Application;
use ferroui_controls_word::WordWinUITheme;
pub use studio_support::theme::font_options;

/// Gives an application the styles of everything in the window. Called once, before the first
/// window.
pub fn install(application: &Application) {
    studio_support::theme::install(application);
    application.styles().add(WordWinUITheme::new().as_style());
}
