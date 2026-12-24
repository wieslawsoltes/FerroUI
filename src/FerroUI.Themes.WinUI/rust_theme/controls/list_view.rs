//! `Controls/ListView.xaml`, converted from XAML by `scripts/themes/xaml_to_rust.py` (#988).
//!
//! Generated: change the document or the converter and run the converter again
//! (docs/xaml-themes.md, section 10). The header of the document:
//!
//! Ported from microsoft-ui-xaml (https://github.com/microsoft/microsoft-ui-xaml),
//! commit 7e4b0c2096be402f51cc8f7d203ebf67cff183d0:
//!   dxaml/xcp/dxaml/themes/generic.xaml (the implicit style of ListView)
//!   controls/dev/CommonStyles/ListViewItem_themeresources.xaml (the implicit style of
//!   ListViewItem, based on DefaultListViewItemStyle of Controls/ListBoxItem.xaml)
//! Copyright (c) Microsoft Corporation. Licensed under the MIT License (see NOTICE.md of the crate).
//!
//! The templates of WinUI's ListView and ListViewItem, which FerroUI ports as controls
//! (ferroui-controls, docs/porting/winui-calculator-gaps.md, LV-1); the Fluent theme has no document
//! for them. Translation notes (docs/porting/winui-theme.md, section 4):
//! - The template keeps WinUI's structure, Border > ScrollViewer (the part ScrollViewer) >
//!   ItemsPresenter. FerroUI's ItemsPresenter has no Header and Footer: the header and the footer
//!   are content presenters above and below it, in a vertical StackPanel, with the padding of the
//!   list around the three, as WinUI's presenter lays them out.
//! - The scroll modes and rails of the scroll viewer (HorizontalScrollMode, VerticalScrollMode,
//!   IsHorizontalRailEnabled, IsVerticalRailEnabled) are not FerroUI properties: the scroll bar
//!   visibilities say the same (Disabled horizontally). ZoomMode stays Disabled, the default.
//! - ItemContainerTransitions (AddDeleteThemeTransition, ContentThemeTransition,
//!   ReorderThemeTransition, EntranceThemeTransition) are theme transitions, which the theme does
//!   not port (G-22).
//! - The items are ListViewItems drawn with DefaultListViewItemStyle (decision D6: the chrome of
//!   ListViewItemPresenter drawn with elements, LBI-6 to LBI-9).
//! - The check box of an item of a list in Multiple (MultiSelectStates of the presenter,
//!   dxaml/xcp/core/core/elements/ListViewBaseItemChrome.cpp) is the template of the :multiselect
//!   pseudo-class of ListViewItem, with the values of the chrome (#1424); the other lists keep the
//!   template of DefaultListViewItemStyle.

#![allow(unused_imports, clippy::all)]

use crate::rust_theme::prelude::*;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::input::InputElement;
use ferroui_base::input::KeyboardNavigation;
use ferroui_base::input::KeyboardNavigationMode;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::layout::Layoutable;
use ferroui_base::layout::Orientation;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::BackgroundSizing;
use ferroui_base::media::FlowDirection;
use ferroui_base::media::Stretch;
use ferroui_base::Thickness;
use ferroui_base::Visual;
use ferroui_controls::automation::AccessibilityView;
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::presenters::ItemsPresenter;
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::shapes::Path;
use ferroui_controls::shapes::Rectangle;
use ferroui_controls::shapes::Shape;
use ferroui_controls::Border;
use ferroui_controls::ContentControl;
use ferroui_controls::Control;
use ferroui_controls::Decorator;
use ferroui_controls::ItemsControl;
use ferroui_controls::ItemsStackPanel;
use ferroui_controls::ListView;
use ferroui_controls::ListViewBase;
use ferroui_controls::ListViewHeaderItem;
use ferroui_controls::ListViewItem;
use ferroui_controls::Panel;
use ferroui_controls::ScrollViewer;
use ferroui_controls::StackPanel;
use ferroui_controls::VirtualizingStackPanel;
use ferroui_markup_xaml::rust_theme::class;
use ferroui_markup_xaml::rust_theme::items_panel;
use ferroui_markup_xaml::rust_theme::named;
use ferroui_markup_xaml::rust_theme::type_key;

/// Adds the resources of the document to `resources`.
pub(crate) fn merge(resources: &Resources) -> Result {
    resources.control_theme("DefaultListViewStyle", default_list_view_style);
    resources.control_theme(type_key::<ListView>(), list_view_theme);
    // ListViewItem: DefaultListViewItemStyle, and the chrome of the multiple selection mode.
    resources.control_theme(type_key::<ListViewItem>(), list_view_item_theme);
    // The header of a group: the implicit style of ListViewHeaderItem of generic.xaml.
    resources.control_theme(type_key::<ListViewHeaderItem>(), list_view_header_item_theme);
    Ok(())
}

/// The resource dictionary of the document, declared in `scope`: the document included
/// (`ResourceInclude`) rather than merged.
#[allow(dead_code)]
pub(crate) fn build(scope: &Scope) -> Result<Ref<ResourceDictionary>> {
    let dictionary = ResourceDictionary::new();
    merge(&Resources::new(&dictionary, scope))?;
    Ok(dictionary)
}

/// The items panel of `default_list_view_style`.
fn default_list_view_style_items_panel(t: &Template<Control>) -> Result<Ref<Panel>> {
    Ok(t.make(ItemsStackPanel::new())
        .set(VirtualizingStackPanel::orientation_property(), Orientation::Vertical)
        .end()
        .upcast())
}

/// The template of `ListView` of `default_list_view_style`.
fn default_list_view_style_template(t: &Template<ListView>) -> Result<Ref<Control>> {
    Ok(t.make(Border::new())
        .template_bind(
            Border::border_brush_property(),
            TemplatedControl::border_brush_property(),
        )
        .template_bind(Border::background_property(), TemplatedControl::background_property())
        .template_bind(
            Border::border_thickness_property(),
            TemplatedControl::border_thickness_property(),
        )
        .template_bind(
            Border::corner_radius_property(),
            TemplatedControl::corner_radius_property(),
        )
        .child(
            Decorator::child_property(),
            t.make(ScrollViewer::new())
                .name("ScrollViewer")?
                .template_bind(
                    ScrollViewer::horizontal_scroll_bar_visibility_property(),
                    ScrollViewer::horizontal_scroll_bar_visibility_property(),
                )
                .template_bind(
                    ScrollViewer::vertical_scroll_bar_visibility_property(),
                    ScrollViewer::vertical_scroll_bar_visibility_property(),
                )
                .template_bind(
                    ScrollViewer::is_deferred_scrolling_enabled_property(),
                    ScrollViewer::is_deferred_scrolling_enabled_property(),
                )
                .template_bind(
                    ScrollViewer::bring_into_view_on_focus_change_property(),
                    ScrollViewer::bring_into_view_on_focus_change_property(),
                )
                .template_bind(
                    ScrollViewer::is_scroll_chaining_enabled_property(),
                    ScrollViewer::is_scroll_chaining_enabled_property(),
                )
                .set(
                    AutomationProperties::accessibility_view_property(),
                    AccessibilityView::Raw,
                )
                .content(
                    ContentControl::content_property(),
                    t.make(StackPanel::new())
                        .template_bind(Layoutable::margin_property(), TemplatedControl::padding_property())
                        .children([
                            t.make(ContentPresenter::new())
                                .template_bind(ContentPresenter::content_property(), ListViewBase::header_property())
                                .template_bind(
                                    ContentPresenter::content_template_property(),
                                    ListViewBase::header_template_property(),
                                )
                                .control(),
                            t.make(ItemsPresenter::new())
                                .name("PART_ItemsPresenter")?
                                .template_bind(
                                    ItemsPresenter::items_panel_property(),
                                    ItemsControl::items_panel_property(),
                                )
                                .control(),
                            t.make(ContentPresenter::new())
                                .template_bind(ContentPresenter::content_property(), ListViewBase::footer_property())
                                .template_bind(
                                    ContentPresenter::content_template_property(),
                                    ListViewBase::footer_template_property(),
                                )
                                .control(),
                        ]),
                )?,
        )
        .control())
}

/// `DefaultListViewStyle`: a control theme of `ListView`.
fn default_list_view_style(theme: &StyleBuilder) -> Result {
    theme.target::<ListView>();
    theme.set(InputElement::is_tab_stop_property(), false);
    theme.set(
        KeyboardNavigation::tab_navigation_property(),
        KeyboardNavigationMode::Once,
    );
    theme.set(ListViewBase::is_swipe_enabled_property(), true);
    theme.set(
        ScrollViewer::horizontal_scroll_bar_visibility_property(),
        ScrollBarVisibility::Disabled,
    );
    theme.set(
        ScrollViewer::vertical_scroll_bar_visibility_property(),
        ScrollBarVisibility::Auto,
    );
    theme.set(ScrollViewer::is_deferred_scrolling_enabled_property(), false);
    theme.set(ScrollViewer::bring_into_view_on_focus_change_property(), true);
    theme.set(
        ItemsControl::items_panel_property(),
        items_panel(theme.scope(), default_list_view_style_items_panel),
    );
    theme.template(default_list_view_style_template);
    Ok(())
}

/// The default control theme of `ListView`.
fn list_view_theme(theme: &StyleBuilder) -> Result {
    theme.target::<ListView>();
    theme.based_on("DefaultListViewStyle")?;
    Ok(())
}

/// The template of `ListViewItem` of `list_view_item_theme`.
fn list_view_item_theme_template(t: &Template<ListViewItem>) -> Result<Ref<Control>> {
    Ok(t.make(Panel::new())
        .name("Root")?
        .children([
            t.make(Border::new())
                .name("Backplate")?
                .set(Layoutable::margin_property(), Thickness::new(4.0, 2.0, 4.0, 2.0))
                .template_bind(Border::background_property(), TemplatedControl::background_property())
                .template_bind(
                    Border::border_brush_property(),
                    TemplatedControl::border_brush_property(),
                )
                .set(Border::background_sizing_property(), BackgroundSizing::InnerBorderEdge)
                .template_bind(
                    Border::border_thickness_property(),
                    TemplatedControl::border_thickness_property(),
                )
                .dynamic(Border::corner_radius_property(), "ListViewItemCornerRadius")
                .set(InputElement::is_hit_test_visible_property(), false)
                .set(TemplatedControl::is_template_focus_target_property(), true)
                .control(),
            t.make(Border::new())
                .name("MultiSelectSquare")?
                .set(Layoutable::margin_property(), Thickness::new(14.0, 0.0, 0.0, 0.0))
                .set(Layoutable::min_width_property(), 20.0)
                .set(Layoutable::height_property(), 20.0)
                .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Left)
                .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center)
                .set(Visual::clip_to_bounds_property(), true)
                .dynamic(Border::corner_radius_property(), "ListViewItemCheckBoxCornerRadius")
                .set(Border::border_thickness_property(), Thickness::uniform(1.0))
                .dynamic(Border::border_brush_property(), "ListViewItemCheckBoxBorderBrush")
                .dynamic(Border::background_property(), "ListViewItemCheckBoxBrush")
                .set(InputElement::is_hit_test_visible_property(), false)
                // E73E at 16 px: the ink of the glyph in the symbol font.
                .child(
                    Decorator::child_property(),
                    t.make(Path::new())
                        .name("MultiSelectCheck")?
                        .static_resource(Path::data_property(), "GlyphGeometryE73E")?
                        .dynamic(Shape::fill_property(), "ListViewItemCheckBrush")
                        .set(Shape::stretch_property(), Stretch::Uniform)
                        .set(Layoutable::width_property(), 13.0)
                        .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Center)
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center)
                        .set(Visual::flow_direction_property(), FlowDirection::LeftToRight)
                        .set(Visual::opacity_property(), 0.0),
                )
                .control(),
            t.make(ContentPresenter::new())
                .name("PART_ContentPresenter")?
                .set(Layoutable::margin_property(), Thickness::new(28.0, 0.0, 0.0, 0.0))
                .template_bind(
                    ContentPresenter::padding_property(),
                    TemplatedControl::padding_property(),
                )
                .template_bind(ContentPresenter::content_property(), ContentControl::content_property())
                .template_bind(
                    ContentPresenter::content_template_property(),
                    ContentControl::content_template_property(),
                )
                .template_bind(
                    ContentPresenter::foreground_property(),
                    TemplatedControl::foreground_property(),
                )
                .template_bind(
                    ContentPresenter::horizontal_content_alignment_property(),
                    ContentControl::horizontal_content_alignment_property(),
                )
                .template_bind(
                    ContentPresenter::vertical_content_alignment_property(),
                    ContentControl::vertical_content_alignment_property(),
                )
                .control(),
        ])
        .control())
}

/// The default control theme of `ListViewItem`.
fn list_view_item_theme(theme: &StyleBuilder) -> Result {
    theme.target::<ListViewItem>();
    theme.based_on("DefaultListViewItemStyle")?;
    // MultiSelectEnabled (the `:multiselect` pseudo-class the list sets in Multiple): the check
    // box of the presenter (CheckMode Inline, the rounded chrome): a square of 20 px
    // (s_multiSelectSquareSize) at 14 px from the left edge (s_multiSelectRoundedSquareInlineMargin)
    // with the corner radius ListViewItemCheckBoxCornerRadius and a border of 1 px
    // (s_multiSelectRoundedSquareThickness) while unselected, the check glyph E73E of 16 px
    // (s_checkMarkGlyphFontSize), and the content moved by 28 px
    // (s_multiSelectRoundedContentOffset). The selection indicator is not shown in Multiple
    // (IsInSelectionIndicatorMode). Only lists in this mode use this template.
    theme.style(nesting().class(":multiselect"), |style| {
        style.template(list_view_item_theme_template);
        Ok(())
    })?;
    // The brushes of the check box (SetMultiSelectCheckBoxBackground, SetMultiSelectCheckBoxBorder,
    // SetMultiSelectCheckBoxForeground), in the order of their precedence.
    theme.style(nesting().class(":multiselect").class(":selected"), |style| {
        style.style(nesting().template().of::<Border>().name("MultiSelectSquare"), |style| {
            style.dynamic(Border::background_property(), "ListViewItemCheckBoxSelectedBrush");
            style.set(Border::border_thickness_property(), Thickness::uniform(0.0));
            Ok(())
        })?;
        style.style(nesting().template().of::<Path>().name("MultiSelectCheck"), |style| {
            style.set(Visual::opacity_property(), 1.0);
            Ok(())
        })?;
        Ok(())
    })?;
    theme.style(
        nesting()
            .class(":multiselect")
            .class(":pointerover")
            .template()
            .of::<Border>()
            .name("MultiSelectSquare"),
        |style| {
            style.dynamic(Border::background_property(), "ListViewItemCheckBoxPointerOverBrush");
            style.dynamic(
                Border::border_brush_property(),
                "ListViewItemCheckBoxPointerOverBorderBrush",
            );
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":multiselect")
            .class(":selected")
            .class(":pointerover")
            .template()
            .of::<Border>()
            .name("MultiSelectSquare"),
        |style| {
            style.dynamic(
                Border::background_property(),
                "ListViewItemCheckBoxSelectedPointerOverBrush",
            );
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":multiselect")
            .class(":pressed")
            .template()
            .of::<Border>()
            .name("MultiSelectSquare"),
        |style| {
            style.dynamic(Border::background_property(), "ListViewItemCheckBoxPressedBrush");
            style.dynamic(
                Border::border_brush_property(),
                "ListViewItemCheckBoxPressedBorderBrush",
            );
            Ok(())
        },
    )?;
    theme.style(
        nesting().class(":multiselect").class(":selected").class(":pressed"),
        |style| {
            style.style(nesting().template().of::<Border>().name("MultiSelectSquare"), |style| {
                style.dynamic(
                    Border::background_property(),
                    "ListViewItemCheckBoxSelectedPressedBrush",
                );
                Ok(())
            })?;
            style.style(nesting().template().of::<Path>().name("MultiSelectCheck"), |style| {
                style.dynamic(Shape::fill_property(), "ListViewItemCheckPressedBrush");
                Ok(())
            })?;
            Ok(())
        },
    )?;
    theme.style(nesting().class(":multiselect").class(":disabled"), |style| {
        style.style(nesting().template().of::<Border>().name("MultiSelectSquare"), |style| {
            style.dynamic(Border::background_property(), "ListViewItemCheckBoxDisabledBrush");
            style.dynamic(
                Border::border_brush_property(),
                "ListViewItemCheckBoxDisabledBorderBrush",
            );
            Ok(())
        })?;
        style.style(nesting().template().of::<Path>().name("MultiSelectCheck"), |style| {
            style.dynamic(Shape::fill_property(), "ListViewItemCheckDisabledBrush");
            Ok(())
        })?;
        Ok(())
    })?;
    theme.style(
        nesting()
            .class(":multiselect")
            .class(":selected")
            .class(":disabled")
            .template()
            .of::<Border>()
            .name("MultiSelectSquare"),
        |style| {
            style.dynamic(
                Border::background_property(),
                "ListViewItemCheckBoxSelectedDisabledBrush",
            );
            Ok(())
        },
    )?;
    Ok(())
}

/// The template of `ListViewHeaderItem` of `list_view_header_item_theme`.
fn list_view_header_item_theme_template(t: &Template<ListViewHeaderItem>) -> Result<Ref<Control>> {
    Ok(t.make(StackPanel::new())
        .template_bind(Panel::background_property(), TemplatedControl::background_property())
        .children([
            t.make(ContentPresenter::new())
                .name("PART_ContentPresenter")?
                .template_bind(Layoutable::margin_property(), TemplatedControl::padding_property())
                .template_bind(ContentPresenter::content_property(), ContentControl::content_property())
                .template_bind(
                    ContentPresenter::content_template_property(),
                    ContentControl::content_template_property(),
                )
                .template_bind(
                    ContentPresenter::horizontal_content_alignment_property(),
                    ContentControl::horizontal_content_alignment_property(),
                )
                .template_bind(
                    ContentPresenter::vertical_content_alignment_property(),
                    ContentControl::vertical_content_alignment_property(),
                )
                .control(),
            t.make(Rectangle::new())
                .dynamic(Shape::stroke_property(), "SystemControlForegroundBaseLowBrush")
                .set(Shape::stroke_thickness_property(), 0.5)
                .set(Layoutable::height_property(), 1.0)
                .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                .set(
                    Layoutable::horizontal_alignment_property(),
                    HorizontalAlignment::Stretch,
                )
                .set(Layoutable::margin_property(), Thickness::new(12.0, 8.0, 12.0, 0.0))
                .control(),
        ])
        .control())
}

/// The default control theme of `ListViewHeaderItem`.
fn list_view_header_item_theme(theme: &StyleBuilder) -> Result {
    theme.target::<ListViewHeaderItem>();
    theme.dynamic(
        TemplatedControl::font_family_property(),
        "ContentControlThemeFontFamily",
    );
    theme.set(TemplatedControl::font_size_property(), 20.0);
    theme.dynamic(TemplatedControl::background_property(), "SystemControlTransparentBrush");
    theme.set(Layoutable::margin_property(), Thickness::new(0.0, 0.0, 0.0, 4.0));
    theme.set(
        TemplatedControl::padding_property(),
        Thickness::new(12.0, 8.0, 12.0, 0.0),
    );
    theme.set(
        ContentControl::horizontal_content_alignment_property(),
        HorizontalAlignment::Left,
    );
    theme.set(
        ContentControl::vertical_content_alignment_property(),
        VerticalAlignment::Top,
    );
    theme.set(Layoutable::min_height_property(), 44.0);
    theme.template(list_view_header_item_theme_template);
    Ok(())
}
