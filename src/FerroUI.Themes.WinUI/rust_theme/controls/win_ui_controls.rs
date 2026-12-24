//! `Controls/WinUIControls.xaml`, converted from XAML by `scripts/themes/xaml_to_rust.py` (#988).
//!
//! Generated: change the document or the converter and run the converter again
//! (docs/xaml-themes.md, section 10). The header of the document:
//!
//! The control themes of the WinUI theme (docs/porting/winui-theme.md): one document per FerroUI
//! control, ported from the styles of microsoft-ui-xaml (https://github.com/microsoft/microsoft-ui-xaml,
//! commit 7e4b0c2096be402f51cc8f7d203ebf67cff183d0) that each document names in its header.
//! A document that is embedded but not ready to be part of the theme is listed in
//! Controls/excluded.txt and not included here.

#![allow(unused_imports, clippy::all)]

use crate::rust_theme::prelude::*;
use ferroui_base::layout::Layoutable;
use ferroui_base::styling::Styles;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::MenuItem;
use ferroui_controls::PathIcon;
use ferroui_markup_xaml::rust_theme::style;

/// Populates `styles` (and its resources) from the document, declared in `scope`.
pub(crate) fn populate(styles: &Ref<Styles>, scope: &Scope) -> Result {
    let scope = &scope.with_styles(styles);
    let resources = Resources::new(&styles.resources(), scope);
    // Foundation: hosts of windows and popups, focus visuals.
    crate::rust_theme::controls::adorner_layer::merge(&resources)?;
    crate::rust_theme::controls::embeddable_control_root::merge(&resources)?;
    resources.includes(&[
        80, // Controls/OverlayPopupHost.xaml
        81, // Controls/PopupRoot.xaml
    ])?;
    crate::rust_theme::controls::theme_variant_scope::merge(&resources)?;
    crate::rust_theme::controls::window::merge(&resources)?;
    // Foundation: text, buttons, check box, radio button, text box, scrolling.
    resources.includes(&[
        82, // Controls/TextBlock.xaml
        83, // Controls/Button.xaml
        84, // Controls/RepeatButton.xaml
        85, // Controls/ToggleButton.xaml
        86, // Controls/RevealStyles.xaml
        87, // Controls/HyperlinkButton.xaml
        88, // Controls/CheckBox.xaml
        89, // Controls/RadioButton.xaml
        90, // Controls/Thumb.xaml
        91, // Controls/ScrollBar.xaml
        92, // Controls/ScrollViewer.xaml
        93, // Controls/TextBox.xaml
    ])?;
    // B1: primitives and simple content.
    resources.includes(&[
        94, // Controls/ToolTip.xaml
        95, // Controls/ProgressBar.xaml
        96, // Controls/Separator.xaml
        97, // Controls/PathIcon.xaml
    ])?;
    // The icons of WinUI that FerroUI ports as controls (docs/porting/winui-controls.md).
    resources.includes(&[
        98,  // Controls/FontIcon.xaml
        99,  // Controls/SymbolIcon.xaml
        100, // Controls/Label.xaml
        101, // Controls/ItemsControl.xaml
        102, // Controls/HeaderedContentControl.xaml
        103, // Controls/GroupBox.xaml
        104, // Controls/SelectableTextBlock.xaml
        105, // Controls/TransitioningContentControl.xaml
        106, // Controls/TextSelectionHandle.xaml
        107, // Controls/DataValidationErrors.xaml
        108, // Controls/GridSplitter.xaml
    ])?;
    // B4: calendar, date and time.
    resources.includes(&[
        109, // Controls/DateTimePickerShared.xaml
        110, // Controls/CalendarDayButton.xaml
        111, // Controls/CalendarButton.xaml
        112, // Controls/CalendarItem.xaml
        113, // Controls/Calendar.xaml
        114, // Controls/CalendarDatePicker.xaml
        115, // Controls/DatePicker.xaml
        116, // Controls/TimePicker.xaml
    ])?;
    // B6: window decorations, notifications, tables and dialogs.
    resources.includes(&[
        117, // Controls/WindowDrawnDecorations.xaml
        118, // Controls/NotificationCard.xaml
    ])?;
    // The status controls of WinUI that FerroUI ports as controls (docs/porting/winui-controls.md);
    // InfoBar uses InfoBarCloseButtonStyle of NotificationCard.xaml.
    resources.includes(&[
        119, // Controls/InfoBar.xaml
        120, // Controls/ContentDialog.xaml
        121, // Controls/InfoBadge.xaml
        122, // Controls/Pivot.xaml
        123, // Controls/SwipeControl.xaml
        124, // Controls/ScrollView.xaml
        125, // Controls/AnnotatedScrollBar.xaml
        126, // Controls/BreadcrumbBar.xaml
        127, // Controls/TitleBar.xaml
        128, // Controls/ProgressRing.xaml
        129, // Controls/WindowNotificationManager.xaml
        130, // Controls/TableView.xaml
        131, // Controls/TableViewCell.xaml
        132, // Controls/TableViewColumnHeader.xaml
        133, // Controls/TableViewRow.xaml
    ])?;
    #[cfg(feature = "dialogs")]
    resources.include(134)?; // Controls/ManagedFileChooser.xaml
                             // B5: navigation, pages, tabs and command bar.
    resources.includes(&[
        135, // Controls/TabStrip.xaml
        136, // Controls/TabStripItem.xaml
        137, // Controls/TabControl.xaml
        138, // Controls/TabItem.xaml
        139, // Controls/SplitView.xaml
        140, // Controls/ContentPage.xaml
        141, // Controls/TabbedPage.xaml
        142, // Controls/NavigationPage.xaml
        143, // Controls/DrawerPage.xaml
    ])?;
    // The navigation of WinUI that FerroUI ports as controls (docs/porting/winui-controls.md):
    // Frame, NavigationView and its items; NavigationView uses the styles of DrawerPage.xaml
    // and NavigationPage.xaml.
    resources.includes(&[
        144, // Controls/Frame.xaml
        145, // Controls/NavigationView.xaml
        146, // Controls/Carousel.xaml
        147, // Controls/CarouselPage.xaml
        148, // Controls/CommandBar.xaml
    ])?;
    // B2: buttons, ranges and expanders.
    resources.includes(&[
        149, // Controls/DropDownButton.xaml
        150, // Controls/SplitButton.xaml
        151, // Controls/ToggleSwitch.xaml
        152, // Controls/Slider.xaml
    ])?;
    #[cfg(feature = "media-controls")]
    resources.include(153)?; // Controls/MediaTransportControls.xaml
    #[cfg(feature = "media-controls")]
    resources.include(154)?; // Controls/CameraCaptureUI.xaml
    resources.include(155)?; // Controls/NumericUpDown.xaml
                             // An input control of WinUI that FerroUI ports as a control (docs/porting/winui-controls.md).
    resources.includes(&[
        156, // Controls/NumberBox.xaml
        157, // Controls/ButtonSpinner.xaml
        158, // Controls/Expander.xaml
        159, // Controls/PipsPager.xaml
    ])?;
    // An input control of WinUI that FerroUI ports as a control (docs/porting/winui-controls.md).
    resources.includes(&[
        160, // Controls/RatingControl.xaml
        161, // Controls/PersonPicture.xaml
        162, // Controls/PagerControl.xaml
        163, // Controls/RefreshContainer.xaml
        164, // Controls/SemanticZoom.xaml
        165, // Controls/RefreshVisualizer.xaml
    ])?;
    // B3: flyouts, menus, lists and selection.
    resources.includes(&[
        166, // Controls/FlyoutPresenter.xaml
        167, // Controls/MenuScrollViewer.xaml
        168, // Controls/MenuFlyoutPresenter.xaml
        169, // Controls/ContextMenu.xaml
        170, // Controls/MenuItem.xaml
        171, // Controls/Menu.xaml
        172, // Controls/ListBoxItem.xaml
        173, // Controls/ListBox.xaml
        174, // Controls/ListView.xaml
        175, // Controls/TabView.xaml
        176, // Controls/GridView.xaml
        177, // Controls/ComboBoxItem.xaml
        178, // Controls/ComboBox.xaml
        179, // Controls/TreeViewItem.xaml
        180, // Controls/TreeView.xaml
        181, // Controls/AutoCompleteBox.xaml
    ])?;
    // An input control of WinUI that FerroUI ports as a control (docs/porting/winui-controls.md).
    resources.include(182)?; // Controls/AutoSuggestBox.xaml
                             // An input control of WinUI that FerroUI ports as a control (docs/porting/winui-controls.md).
    resources.include(183)?; // Controls/RadioButtons.xaml
                             // WinUI's RichEditBox (docs/porting/winui-rich-text.md).
    resources.include(184)?; // Controls/RichEditBox.xaml
                             // The icon of a menu item (MenuItem.Icon, a logical child of the item): unscaled, in the
                             // IconRoot Viewbox of 16 of the template of MenuFlyoutItem (DEVIATIONS.md, PI-3). A style of
                             // the theme rather than of the control theme of PathIcon, whose nested styles cannot name a
                             // parent (the selector MenuItem > ^ there matched every path icon).
    styles.add(style(scope, of::<MenuItem>().child().of::<PathIcon>(), |style| {
        style.set(Layoutable::width_property(), f64::NAN);
        style.set(Layoutable::height_property(), f64::NAN);
        style.static_resource(TemplatedControl::template_property(), "PathIconUnscaledTemplate")?;
        Ok(())
    })?);
    Ok(())
}

/// The styles of the document, declared in `scope`: the document included (`StyleInclude`).
#[allow(dead_code)]
pub(crate) fn build(scope: &Scope) -> Result<Ref<Styles>> {
    let styles = Styles::new();
    populate(&styles, scope)?;
    Ok(styles)
}
