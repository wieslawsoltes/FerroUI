//! `WinUITheme.xaml`, converted from XAML by `scripts/themes/xaml_to_rust.py` (#988).
//!
//! Generated: change the document or the converter and run the converter again
//! (docs/xaml-themes.md, section 10). The header of the document:
//!
//! The WinUI theme: the theme of a WinUI 3 application of microsoft-ui-xaml
//! (https://github.com/microsoft/microsoft-ui-xaml, commit 7e4b0c2096be402f51cc8f7d203ebf67cff183d0),
//! generic.xaml with the theme resources of XamlControlsResources merged over it, ported to FerroUI
//! (docs/porting/winui-theme.md). Copyright (c) Microsoft Corporation for the ported documents;
//! licensed under the MIT License (see NOTICE.md of the crate).
//!
//! The resources: the accent colour of the system, the system colours (Accents/SystemColors, the
//! colours of the platform in high contrast), and one document per source document of the theme,
//! in the order of the merge of WinUI. The list between the markers is written by
//! scripts/winui-theme/convert.py.

#![allow(unused_imports, clippy::all)]

use crate::accents::SystemAccentColors;
use crate::accents::SystemColors;
use crate::rust_theme::prelude::*;
use ferroui_base::styling::Styles;

/// Populates `styles` (and its resources) from the document, declared in `scope`.
pub(crate) fn populate(styles: &Ref<Styles>, scope: &Scope) -> Result {
    let scope = &scope.with_styles(styles);
    let resources = Resources::new(&styles.resources(), scope);
    resources.merge(SystemAccentColors::new());
    resources.merge(SystemColors::new());
    // resources:begin (written by scripts/winui-theme/convert.py; do not edit)
    resources.includes(&[
        1,  // Resources/Generic.xaml
        2,  // Resources/Common_themeresources.xaml
        3,  // Resources/Common_themeresources_any.xaml
        4,  // Resources/Deprecated_themeresources_any.xaml
        5,  // Resources/RichEditBox_themeresources.xaml
        6,  // Resources/PasswordBox_themeresources.xaml
        7,  // Resources/TextBox_themeresources.xaml
        8,  // Resources/MenuFlyout_themeresources.xaml
        9,  // Resources/AcrylicBrush_themeresources.xaml
        10, // Resources/RevealBrush_themeresources.xaml
        11, // Resources/Deprecated_themeresources.xaml
        12, // Resources/Hyperlink_themeresources.xaml
        13, // Resources/HyperlinkButton_themeresources.xaml
        14, // Resources/RadioButton_themeresources.xaml
        15, // Resources/AppBarButton_themeresources.xaml
        16, // Resources/AppBarSeparator_themeresources.xaml
        17, // Resources/AppBarToggleButton_themeresources.xaml
        18, // Resources/ListBox_themeresources.xaml
        19, // Resources/ToggleSwitch_themeresources.xaml
        20, // Resources/CommandBar_themeresources.xaml
        21, // Resources/GridViewItem_themeresources.xaml
        22, // Resources/ListViewItem_themeresources.xaml
        23, // Resources/TextBlock_themeresources.xaml
        24, // Resources/TextBlock_themeresources_v2.5.xaml
        25, // Resources/FlyoutPresenter_themeresources.xaml
        26, // Resources/Button_themeresources.xaml
        27, // Resources/ToggleButton_themeresources.xaml
        28, // Resources/CornerRadius_themeresources.xaml
        29, // Resources/MediaTransportControls_themeresources.xaml
        30, // Resources/RepeatButton_themeresources.xaml
        31, // Resources/CalendarDatePicker_themeresources.xaml
        32, // Resources/CalendarView_themeresources.xaml
        33, // Resources/CheckBox_themeresources.xaml
        34, // Resources/ContentDialog_themeresources.xaml
        35, // Resources/DatePicker_themeresources.xaml
        36, // Resources/DateTimePickerFlyout_themeresources.xaml
        37, // Resources/FlipView_themeresources.xaml
        38, // Resources/FlipViewItem_themeresources.xaml
        39, // Resources/Pivot_themeresources.xaml
        40, // Resources/ScrollBar_themeresources.xaml
        41, // Resources/ScrollViewer_themeresources.xaml
        42, // Resources/Slider_themeresources.xaml
        43, // Resources/TimePicker_themeresources.xaml
        44, // Resources/ToolTip_themeresources.xaml
        45, // Resources/RatingControl_themeresources.xaml
        46, // Resources/InfoBadge_themeresources.xaml
        47, // Resources/NavigationView_themeresources.xaml
        48, // Resources/NavigationBackButton_themeresources.xaml
        49, // Resources/PersonPicture_themeresources.xaml
        50, // Resources/RefreshContainer_themeresources.xaml
        51, // Resources/RefreshVisualizer_themeresources.xaml
        52, // Resources/MenuBar_themeresources.xaml
        53, // Resources/TreeView_themeresources.xaml
        54, // Resources/ScrollView_themeresources.xaml
        55, // Resources/SwipeControl_themeresources.xaml
        56, // Resources/SplitButton_themeresources.xaml
        57, // Resources/DropDownButton_themeresources.xaml
        58, // Resources/RadioButtons_themeresources.xaml
        59, // Resources/TabView_themeresources.xaml
        60, // Resources/AutoSuggestBox_themeresources.xaml
        61, // Resources/ComboBox_themeresources.xaml
        62, // Resources/SplitView_themeresources.xaml
        63, // Resources/ProgressBar_themeresources.xaml
        64, // Resources/ProgressRing_themeresources.xaml
        65, // Resources/NumberBox_themeresources.xaml
        66, // Resources/Expander_themeresources.xaml
        67, // Resources/PagerControl_themeresources.xaml
        68, // Resources/InfoBar_themeresources.xaml
        69, // Resources/BreadcrumbBar_themeresources.xaml
        70, // Resources/PipsPager_themeresources.xaml
        71, // Resources/AnnotatedScrollBar_themeresources.xaml
        72, // Resources/SelectorBar_themeresources.xaml
        73, // Resources/TitleBar_themeresources.xaml
        74, // Resources/TabularSurfaces_themeresources.xaml
        75, // Resources/TableView_themeresources.xaml
        76, // Resources/ResizeGripper_themeresources.xaml
        77, // Resources/ThemeShadows.xaml
        78, // Resources/Glyphs.xaml
    ])?;
    // resources:end
    // The labels of the commands of the context flyout of the text controls (not part of the
    // WinUI theme: WinUI takes them from the resources of the framework).
    resources.include(79)?; // Strings/InvariantResources.xaml
                            // Not part of the merged dictionaries: the theme looks it up first when its density style is compact.
    resources.deferred("CompactStyles", |scope| {
        Ok(value(crate::rust_theme::density_styles::compact::build(scope)?))
    });
    styles.add(crate::rust_theme::controls::win_ui_controls::build(scope)?);
    Ok(())
}

/// The styles of the document, declared in `scope`: the document included (`StyleInclude`).
#[allow(dead_code)]
pub(crate) fn build(scope: &Scope) -> Result<Ref<Styles>> {
    let styles = Styles::new();
    populate(&styles, scope)?;
    Ok(styles)
}
