//! Export the editor's native control dependencies to applications that trim themes.
//!
//! These controls are constructed inside this library, outside the application's
//! source scan. Exporting their roots keeps the default theme templates available
//! without requiring hosts to disable trimming or duplicate this implementation list.

#[cfg(feature = "ferroui")]
fn main() {
    ferroui_build::Build::from_env()
        .type_system(ferroui_build::TypeSystem::Model)
        .theme_roots(&[
            "Button",
            "CheckBox",
            "ComboBox",
            "CommandBar",
            "CommandBarButton",
            "ContextMenu",
            "ContentDialog",
            "Expander",
            "FlyoutPresenter",
            "ListBox",
            "Menu",
            "MenuItem",
            "NumberBox",
            "PathIcon",
            "Popup",
            "ScrollViewer",
            "Separator",
            "Slider",
            "TextBlock",
            "TextBox",
            "ToggleButton",
            "ToolTip",
        ])
        .run();
}

#[cfg(not(feature = "ferroui"))]
fn main() {}
