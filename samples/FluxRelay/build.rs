//! Selects the stock WinUI theme resources needed by this control-only game.

#[cfg(feature = "ui")]
fn main() {
    ferroui_build::Build::from_env()
        .type_system(ferroui_build::TypeSystem::Model)
        .theme("WinUITheme")
        .theme_roots(&[
            "Button",
            "ToggleButton",
            "Slider",
            "ProgressBar",
            "Expander",
            "InfoBar",
            "ScrollViewer",
            "ToolTip",
        ])
        .run();
}

#[cfg(not(feature = "ui"))]
fn main() {}
