//! Generates the trimmed WinUI theme part table for the controls used in `physics-sandbox`.

fn main() {
    ferroui_build::Build::from_env()
        .type_system(ferroui_build::TypeSystem::Model)
        .theme("WinUITheme")
        // Ribbon templates and their detached popup roots instantiate these
        // stock controls inside the component crate, outside this app's scan.
        .theme_roots(&[
            "Button",
            "ToggleButton",
            "TextBox",
            "MenuItem",
            "MenuFlyoutPresenter",
            "ListBox",
            "ListBoxItem",
            "ScrollViewer",
            "ToolTip",
        ])
        .run();
}
