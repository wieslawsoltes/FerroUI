//! `Controls/TabView.xaml`, converted from XAML by `scripts/themes/xaml_to_rust.py` (#988).
//!
//! Generated: change the document or the converter and run the converter again
//! (docs/xaml-themes.md, section 10). The header of the document:
//!
//! Ported from microsoft-ui-xaml (https://github.com/microsoft/microsoft-ui-xaml),
//! commit 7e4b0c2096be402f51cc8f7d203ebf67cff183d0:
//!   controls/dev/TabView/TabView.xaml (DefaultTabViewStyle and the implicit styles of TabView,
//!   TabViewListView and TabViewItem, and TabScrollViewerStyle; the resources of
//!   controls/dev/TabView/TabView_themeresources.xaml are Resources/TabView_themeresources.xaml)
//! Copyright (c) Microsoft Corporation. Licensed under the MIT License (see NOTICE.md of the crate).
//!
//! The templates of WinUI's TabView, TabViewListView and TabViewItem, which FerroUI ports as
//! controls (ferroui-controls, src/FerroUI.Controls/tab_view). TabViewButtonStyle,
//! TabViewCloseButtonStyle and TabViewScrollButtonStyle are the ones of Controls/TabControl.xaml,
//! where the same source is ported for FerroUI's TabControl (whose control theme keeps the key
//! DefaultTabViewStyle: the key of TabView here is its type only).
//! Translation notes (docs/porting/winui-theme.md, section 4):
//! - The control finds WinUI's parts by name, as TabView.cpp does, except the columns
//!   LeftContentColumn, TabColumn, AddButtonColumn and RightContentColumn, which are the four
//!   columns of TabContainerGrid in that order (a ColumnDefinition has no x:Name here): TabContainerGrid, TabListView, AddButton,
//!   RightContentPresenter and TabContentPresenter. It gives the list its items
//!   (TabItemsSource, or TabItems) and its ItemTemplate in code; CanReorderTabs, CanDragTabs and
//!   AllowDropTabs are not bound (dragging tabs is not ported) and ItemTemplateSelector has no
//!   counterpart of TabView.
//! - The visual states the control sets are pseudo-classes: SingleBottomBorderLine of TabView is
//!   :single-bottom-border-line; LeftBottomBorderLineShort and RightBottomBorderLineShort of the
//!   list are :left-bottom-border-line-short and :right-bottom-border-line-short; the states of
//!   TabViewItem are :close-button-collapsed (CloseButtonVisible without it), :compact
//!   (StandardWidth without it), :icon (NoIcon without it), :foreground-set, and
//!   :no-bottom-border-line, :left-of-selected-tab and :right-of-selected-tab
//!   (NormalBottomBorderLine without them). NoBottomBorderLine of the list and of the scroll
//!   viewer, which only a dragged tab sets, is left out with dragging.
//! - FerroUI's ItemsPresenter has no Header and Footer: the 4 px header and footer of the strip,
//!   with their bottom border lines, are the elements TabsItemsPresenterHeader and
//!   TabsItemsPresenterFooter beside the items presenter (the control reads their widths). The
//!   ItemsStackPanel of the list is horizontal.
//! - TabScrollViewerStyle is TabViewScrollViewerStyle (the key TabScrollViewerStyle is the one of
//!   TabControl, whose buttons scroll by commands): the scroll buttons are shown by the
//!   MenuScrollingVisibilityConverter of the offset, extent and viewport (the source shows them by
//!   ComputedHorizontalScrollBarVisibility), and the control scrolls 50 px per click and enables
//!   them at the ends of the range in code, as TabView.cpp does.
//! - The glyphs E710 (Add), E711 (Cancel), EDD9 and EDDA of the buttons are paths of the glyph
//!   geometries (section 4.7), as high as the font size of the source.
//! - The Grids LayoutRoot and TabContainer of TabViewItem are Borders of the same names around
//!   Grids. SelectedBackgroundPath is a Path in a Canvas whose geometry is
//!   TabViewTemplateSettings.TabGeometry, which the tab computes from its size. The header
//!   presenter is the ContentPresenter named ContentPresenter, whose content the tab sets to its
//!   Header in code; the tab has no PART_ContentPresenter, so its Content is shown only by the
//!   TabContentPresenter of the tab view. The icon is the IconElement of the template settings.
//! - The states PointerOverSelected and PressedSelected set what Selected sets: ^:selected,
//!   written after the pointer states, applies to them. The selected tab is drawn above its
//!   neighbours (Canvas.ZIndex 20 of the code). LayoutRoot.Background="Transparent" of the
//!   selected states is left out (the tab container's background makes the tab hit-testable).
//! - The drag visual TabDragVisualContainer and the states of dragging and reordering
//!   (DragStates, ReorderHintStates, DragDropVisualStates, DataVirtualizationStates) are left out
//!   with dragging. ItemContainerTransitions are theme transitions, not ported (G-22).
//!   KeyboardAcceleratorPlacementMode, HighContrastAdjustment, IsTextScaleFactorEnabled and
//!   OpticalMarginAlignment have no counterpart.

#![allow(unused_imports, clippy::all)]

use crate::rust_theme::prelude::*;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::data::MultiBinding;
use ferroui_base::input::gesture_recognizers::ScrollGestureRecognizer;
use ferroui_base::input::InputElement;
use ferroui_base::input::KeyboardNavigation;
use ferroui_base::input::KeyboardNavigationMode;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::layout::Layoutable;
use ferroui_base::layout::Orientation;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::BackgroundSizing;
use ferroui_base::media::FontWeight;
use ferroui_base::media::Geometry;
use ferroui_base::media::Stretch;
use ferroui_base::styling::Selectors;
use ferroui_base::Size;
use ferroui_base::StyledElement;
use ferroui_base::Thickness;
use ferroui_base::Vector;
use ferroui_base::Visual;
use ferroui_controls::automation::AccessibilityView;
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::converters::MenuScrollingVisibilityConverter;
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::presenters::ItemsPresenter;
use ferroui_controls::presenters::ScrollContentPresenter;
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::shapes::Path;
use ferroui_controls::shapes::Shape;
use ferroui_controls::Border;
use ferroui_controls::Button;
use ferroui_controls::Canvas;
use ferroui_controls::ColumnDefinition;
use ferroui_controls::ColumnDefinitions;
use ferroui_controls::ContentControl;
use ferroui_controls::Control;
use ferroui_controls::Decorator;
use ferroui_controls::Grid;
use ferroui_controls::GridLength;
use ferroui_controls::ItemsControl;
use ferroui_controls::ItemsStackPanel;
use ferroui_controls::ListViewBase;
use ferroui_controls::Panel;
use ferroui_controls::RepeatButton;
use ferroui_controls::RowDefinitions;
use ferroui_controls::ScrollViewer;
use ferroui_controls::StackPanel;
use ferroui_controls::TabView;
use ferroui_controls::TabViewItem;
use ferroui_controls::TabViewItemTemplateSettings;
use ferroui_controls::TabViewListView;
use ferroui_controls::Viewbox;
use ferroui_controls::VirtualizingStackPanel;
use ferroui_markup_xaml::rust_theme::class;
use ferroui_markup_xaml::rust_theme::items_panel;
use ferroui_markup_xaml::rust_theme::named;
use ferroui_markup_xaml::rust_theme::type_key;

/// Adds the resources of the document to `resources`.
pub(crate) fn merge(resources: &Resources) -> Result {
    resources.control_theme("TabViewScrollViewerStyle", tab_view_scroll_viewer_style);
    resources.control_theme(type_key::<TabView>(), tab_view_theme);
    resources.control_theme(type_key::<TabViewListView>(), tab_view_list_view_theme);
    resources.control_theme(type_key::<TabViewItem>(), tab_view_item_theme);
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

/// The template of `ScrollViewer` of `tab_view_scroll_viewer_style`.
fn tab_view_scroll_viewer_style_template(t: &Template<ScrollViewer>) -> Result<Ref<Control>> {
    Ok(t.make(Border::new())
        .name("Root")?
        .set(Border::background_sizing_property(), BackgroundSizing::InnerBorderEdge)
        .template_bind(Border::background_property(), TemplatedControl::background_property())
        .template_bind(
            Border::border_brush_property(),
            TemplatedControl::border_brush_property(),
        )
        .template_bind(
            Border::border_thickness_property(),
            TemplatedControl::border_thickness_property(),
        )
        .child(
            Decorator::child_property(),
            t.make(Grid::new())
                .with(|e| {
                    e.set_column_definitions(literal(ColumnDefinitions::parse("Auto,*,Auto"))?);
                    Ok(())
                })?
                .children([
                    t.make(Border::new())
                        .name("LeftBottomBorderLine")?
                        .set(Layoutable::min_width_property(), 2.0)
                        .dynamic(Border::background_property(), "TabViewBorderBrush")
                        .set(Layoutable::height_property(), 1.0)
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                        .control(),
                    t.make(Border::new())
                        .name("RightBottomBorderLine")?
                        .set(Grid::column_property(), 2)
                        .dynamic(Border::background_property(), "TabViewBorderBrush")
                        .set(Layoutable::height_property(), 1.0)
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                        .control(),
                    t.make(Border::new())
                        .name("ScrollDecreaseButtonContainer")?
                        .dynamic(
                            Decorator::padding_property(),
                            "TabViewItemLeftScrollButtonContainerPadding",
                        )
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                        .bind(Visual::is_visible_property(), {
                            let binding = MultiBinding::new()
                                .with_converter_value(Some(MenuScrollingVisibilityConverter::instance()))
                                .with_converter_parameter(value("-1".to_string()));
                            let bindings = binding.bindings();
                            bindings.add(
                                path()
                                    .templated_parent()
                                    .prop(ScrollViewer::horizontal_scroll_bar_visibility_property())
                                    .binding(),
                            );
                            bindings.add(
                                path()
                                    .templated_parent()
                                    .prop(ScrollViewer::offset_property())
                                    .member::<Vector>("X")
                                    .binding(),
                            );
                            bindings.add(
                                path()
                                    .templated_parent()
                                    .prop(ScrollViewer::extent_property())
                                    .member::<Size>("Width")
                                    .binding(),
                            );
                            bindings.add(
                                path()
                                    .templated_parent()
                                    .prop(ScrollViewer::viewport_property())
                                    .member::<Size>("Width")
                                    .binding(),
                            );
                            binding
                        })
                        .child(
                            Decorator::child_property(),
                            t.make(RepeatButton::new())
                                .name("ScrollDecreaseButton")?
                                .static_resource(StyledElement::theme_property(), "TabViewScrollButtonStyle")?
                                .set(
                                    AutomationProperties::accessibility_view_property(),
                                    AccessibilityView::Raw,
                                )
                                .set(InputElement::is_tab_stop_property(), false)
                                .set(RepeatButton::delay_property(), 50)
                                .set(RepeatButton::interval_property(), 100)
                                .content(
                                    ContentControl::content_property(),
                                    t.make(Path::new())
                                        .static_resource(Path::data_property(), "GlyphGeometryEDD9")?
                                        .bind(
                                            Shape::fill_property(),
                                            path()
                                                .ancestor_of::<RepeatButton>(0)
                                                .prop(TemplatedControl::foreground_property())
                                                .binding(),
                                        )
                                        .set(Shape::stretch_property(), Stretch::Uniform)
                                        .static_resource(
                                            Layoutable::height_property(),
                                            "TabViewItemScrollButonFontSize",
                                        )?,
                                )?,
                        )
                        .control(),
                    t.make(ScrollContentPresenter::new())
                        .name("PART_ContentPresenter")?
                        .set(Grid::column_property(), 1)
                        .set(ContentPresenter::padding_property(), Thickness::new(1.0, 0.0, 0.0, 0.0))
                        .template_bind(
                            ContentPresenter::content_template_property(),
                            ContentControl::content_template_property(),
                        )
                        .with(|e| {
                            let items = InputElement::gesture_recognizers(e);
                            items.add(
                                t.make(ScrollGestureRecognizer::new())
                                    .bind(
                                        ScrollGestureRecognizer::can_horizontally_scroll_property(),
                                        path()
                                            .named(t.names(), "PART_ContentPresenter")
                                            .prop(ScrollContentPresenter::can_horizontally_scroll_property())
                                            .binding(),
                                    )
                                    .bind(
                                        ScrollGestureRecognizer::can_vertically_scroll_property(),
                                        path()
                                            .named(t.names(), "PART_ContentPresenter")
                                            .prop(ScrollContentPresenter::can_vertically_scroll_property())
                                            .binding(),
                                    )
                                    .bind(
                                        ScrollGestureRecognizer::offset_property(),
                                        path()
                                            .named(t.names(), "PART_ContentPresenter")
                                            .prop(ScrollContentPresenter::offset_property())
                                            .binding(),
                                    )
                                    .bind(
                                        ScrollGestureRecognizer::viewport_property(),
                                        path()
                                            .named(t.names(), "PART_ContentPresenter")
                                            .prop(ScrollContentPresenter::viewport_property())
                                            .binding(),
                                    )
                                    .bind(
                                        ScrollGestureRecognizer::extent_property(),
                                        path()
                                            .named(t.names(), "PART_ContentPresenter")
                                            .prop(ScrollContentPresenter::extent_property())
                                            .binding(),
                                    )
                                    .end(),
                            );
                            Ok(())
                        })?
                        .control(),
                    t.make(Border::new())
                        .name("ScrollIncreaseButtonContainer")?
                        .set(Grid::column_property(), 2)
                        .dynamic(
                            Decorator::padding_property(),
                            "TabViewItemRightScrollButtonContainerPadding",
                        )
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                        .bind(Visual::is_visible_property(), {
                            let binding = MultiBinding::new()
                                .with_converter_value(Some(MenuScrollingVisibilityConverter::instance()))
                                .with_converter_parameter(value("-1".to_string()));
                            let bindings = binding.bindings();
                            bindings.add(
                                path()
                                    .templated_parent()
                                    .prop(ScrollViewer::horizontal_scroll_bar_visibility_property())
                                    .binding(),
                            );
                            bindings.add(
                                path()
                                    .templated_parent()
                                    .prop(ScrollViewer::offset_property())
                                    .member::<Vector>("X")
                                    .binding(),
                            );
                            bindings.add(
                                path()
                                    .templated_parent()
                                    .prop(ScrollViewer::extent_property())
                                    .member::<Size>("Width")
                                    .binding(),
                            );
                            bindings.add(
                                path()
                                    .templated_parent()
                                    .prop(ScrollViewer::viewport_property())
                                    .member::<Size>("Width")
                                    .binding(),
                            );
                            binding
                        })
                        .child(
                            Decorator::child_property(),
                            t.make(RepeatButton::new())
                                .name("ScrollIncreaseButton")?
                                .static_resource(StyledElement::theme_property(), "TabViewScrollButtonStyle")?
                                .set(
                                    AutomationProperties::accessibility_view_property(),
                                    AccessibilityView::Raw,
                                )
                                .set(InputElement::is_tab_stop_property(), false)
                                .set(RepeatButton::delay_property(), 50)
                                .set(RepeatButton::interval_property(), 100)
                                .content(
                                    ContentControl::content_property(),
                                    t.make(Path::new())
                                        .static_resource(Path::data_property(), "GlyphGeometryEDDA")?
                                        .bind(
                                            Shape::fill_property(),
                                            path()
                                                .ancestor_of::<RepeatButton>(0)
                                                .prop(TemplatedControl::foreground_property())
                                                .binding(),
                                        )
                                        .set(Shape::stretch_property(), Stretch::Uniform)
                                        .static_resource(
                                            Layoutable::height_property(),
                                            "TabViewItemScrollButonFontSize",
                                        )?,
                                )?,
                        )
                        .control(),
                ]),
        )
        .control())
}

/// `TabViewScrollViewerStyle`: a control theme of `ScrollViewer`.
fn tab_view_scroll_viewer_style(theme: &StyleBuilder) -> Result {
    theme.target::<ScrollViewer>();
    theme.template(tab_view_scroll_viewer_style_template);
    Ok(())
}

/// The template of `TabView` of `tab_view_theme`.
fn tab_view_theme_template(t: &Template<TabView>) -> Result<Ref<Control>> {
    Ok(t.make(Grid::new())
        .with(|e| {
            e.set_row_definitions(literal(RowDefinitions::parse("Auto,*"))?);
            Ok(())
        })?
        .children([
            t.make(Grid::new())
                .name("TabContainerGrid")?
                .template_bind(Panel::background_property(), TemplatedControl::background_property())
                .with(|e| {
                    let items = Grid::column_definitions(e);
                    items.add(
                        t.make(ColumnDefinition::new())
                            .set(ColumnDefinition::width_property(), GridLength::auto())
                            .set(ColumnDefinition::min_width_property(), 2.0)
                            .end()
                            .into(),
                    );
                    items.add(
                        t.make(ColumnDefinition::new())
                            .set(ColumnDefinition::width_property(), GridLength::auto())
                            .end()
                            .into(),
                    );
                    items.add(
                        t.make(ColumnDefinition::new())
                            .set(ColumnDefinition::width_property(), GridLength::auto())
                            .end()
                            .into(),
                    );
                    items.add(
                        t.make(ColumnDefinition::new())
                            .set(ColumnDefinition::width_property(), literal(GridLength::parse("*"))?)
                            .end()
                            .into(),
                    );
                    Ok(())
                })?
                .children([
                    t.make(Border::new())
                        .name("LeftBottomBorderLine")?
                        .dynamic(Border::background_property(), "TabViewBorderBrush")
                        .set(Layoutable::height_property(), 1.0)
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                        .control(),
                    t.make(Border::new())
                        .name("RightBottomBorderLine")?
                        .set(Grid::column_property(), 2)
                        .set(Grid::column_span_property(), 2)
                        .dynamic(Border::background_property(), "TabViewBorderBrush")
                        .set(Layoutable::height_property(), 1.0)
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                        .control(),
                    t.make(ContentPresenter::new())
                        .name("LeftContentPresenter")?
                        .set(Grid::column_property(), 0)
                        .template_bind(
                            ContentPresenter::content_property(),
                            TabView::tab_strip_header_property(),
                        )
                        .template_bind(
                            ContentPresenter::content_template_property(),
                            TabView::tab_strip_header_template_property(),
                        )
                        .control(),
                    t.make(TabViewListView::new())
                        .name("TabListView")?
                        .set(Grid::column_property(), 1)
                        .set(
                            Layoutable::horizontal_alignment_property(),
                            HorizontalAlignment::Stretch,
                        )
                        .template_bind(
                            TemplatedControl::padding_property(),
                            TemplatedControl::padding_property(),
                        )
                        .control(),
                    t.make(Border::new())
                        .set(Grid::column_property(), 2)
                        .template_bind(
                            Visual::is_visible_property(),
                            TabView::is_add_tab_button_visible_property(),
                        )
                        .dynamic(Decorator::padding_property(), "TabViewItemAddButtonContainerPadding")
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                        .child(
                            Decorator::child_property(),
                            t.make(Button::new())
                                .name("AddButton")?
                                .static_resource(StyledElement::theme_property(), "TabViewButtonStyle")?
                                .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Center)
                                .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center)
                                .template_bind(Button::command_property(), TabView::add_tab_button_command_property())
                                .template_bind(
                                    Button::command_parameter_property(),
                                    TabView::add_tab_button_command_parameter_property(),
                                )
                                // E710 at TabViewItemAddButtonFontSize.
                                .content(
                                    ContentControl::content_property(),
                                    t.make(Path::new())
                                        .static_resource(Path::data_property(), "GlyphGeometryE710")?
                                        .bind(
                                            Shape::fill_property(),
                                            path()
                                                .ancestor_of::<Button>(0)
                                                .prop(TemplatedControl::foreground_property())
                                                .binding(),
                                        )
                                        .set(Shape::stretch_property(), Stretch::Uniform)
                                        .dynamic(Layoutable::height_property(), "TabViewItemAddButtonFontSize"),
                                )?,
                        )
                        .control(),
                    t.make(ContentPresenter::new())
                        .name("RightContentPresenter")?
                        .set(Grid::column_property(), 3)
                        .set(
                            Layoutable::horizontal_alignment_property(),
                            HorizontalAlignment::Stretch,
                        )
                        .template_bind(
                            ContentPresenter::content_property(),
                            TabView::tab_strip_footer_property(),
                        )
                        .template_bind(
                            ContentPresenter::content_template_property(),
                            TabView::tab_strip_footer_template_property(),
                        )
                        .control(),
                ])
                .control(),
            t.make(ContentPresenter::new())
                .name("TabContentPresenter")?
                .set(Grid::row_property(), 1)
                .template_bind(
                    ContentPresenter::border_brush_property(),
                    TemplatedControl::border_brush_property(),
                )
                .template_bind(
                    ContentPresenter::border_thickness_property(),
                    TemplatedControl::border_thickness_property(),
                )
                .template_bind(
                    ContentPresenter::corner_radius_property(),
                    TemplatedControl::corner_radius_property(),
                )
                .control(),
        ])
        .control())
}

/// The default control theme of `TabView`.
fn tab_view_theme(theme: &StyleBuilder) -> Result {
    theme.target::<TabView>();
    theme.set(Layoutable::vertical_alignment_property(), VerticalAlignment::Top);
    theme.dynamic(TemplatedControl::padding_property(), "TabViewHeaderPadding");
    theme.set(InputElement::is_tab_stop_property(), false);
    theme.dynamic(TemplatedControl::background_property(), "TabViewBackground");
    theme.template(tab_view_theme_template);
    // SingleBottomBorderLine
    theme.style(
        nesting()
            .class(":single-bottom-border-line")
            .template()
            .of::<Border>()
            .name("LeftBottomBorderLine"),
        |style| {
            style.set(Grid::column_span_property(), 4);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":single-bottom-border-line")
            .template()
            .of::<Border>()
            .name("RightBottomBorderLine"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    Ok(())
}

/// The items panel of `tab_view_list_view_theme`.
fn tab_view_list_view_theme_items_panel(t: &Template<Control>) -> Result<Ref<Panel>> {
    Ok(t.make(ItemsStackPanel::new())
        .set(VirtualizingStackPanel::orientation_property(), Orientation::Horizontal)
        .end()
        .upcast())
}

/// The template of `TabViewListView` of `tab_view_list_view_theme`.
fn tab_view_list_view_theme_template(t: &Template<TabViewListView>) -> Result<Ref<Control>> {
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
                .static_resource(StyledElement::theme_property(), "TabViewScrollViewerStyle")?
                .set(
                    AutomationProperties::accessibility_view_property(),
                    AccessibilityView::Raw,
                )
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
                .set(InputElement::is_tab_stop_property(), false)
                .content(
                    ContentControl::content_property(),
                    t.make(StackPanel::new())
                        .name("TabsItemsPresenter")?
                        .set(StackPanel::orientation_property(), Orientation::Horizontal)
                        .template_bind(Layoutable::margin_property(), TemplatedControl::padding_property())
                        .children([
                            t.make(Panel::new())
                                .name("TabsItemsPresenterHeader")?
                                .set(Layoutable::width_property(), 4.0)
                                .children([t
                                    .make(Border::new())
                                    .name("LeftBottomBorderLine")?
                                    .dynamic(Border::background_property(), "TabViewBorderBrush")
                                    .set(Layoutable::width_property(), 4.0)
                                    .set(Layoutable::height_property(), 1.0)
                                    .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                                    .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Left)
                                    .control()])
                                .control(),
                            t.make(ItemsPresenter::new())
                                .name("PART_ItemsPresenter")?
                                .template_bind(
                                    ItemsPresenter::items_panel_property(),
                                    ItemsControl::items_panel_property(),
                                )
                                .control(),
                            t.make(Panel::new())
                                .name("TabsItemsPresenterFooter")?
                                .set(Layoutable::width_property(), 4.0)
                                .children([t
                                    .make(Border::new())
                                    .name("RightBottomBorderLine")?
                                    .dynamic(Border::background_property(), "TabViewBorderBrush")
                                    .set(Layoutable::width_property(), 4.0)
                                    .set(Layoutable::height_property(), 1.0)
                                    .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                                    .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right)
                                    .control()])
                                .control(),
                        ]),
                )?,
        )
        .control())
}

/// The default control theme of `TabViewListView`.
fn tab_view_list_view_theme(theme: &StyleBuilder) -> Result {
    theme.target::<TabViewListView>();
    theme.set(Layoutable::vertical_alignment_property(), VerticalAlignment::Top);
    theme.set(InputElement::is_tab_stop_property(), false);
    theme.set(
        KeyboardNavigation::tab_navigation_property(),
        KeyboardNavigationMode::Once,
    );
    theme.set(ListViewBase::is_swipe_enabled_property(), false);
    theme.set(
        ScrollViewer::horizontal_scroll_bar_visibility_property(),
        ScrollBarVisibility::Auto,
    );
    theme.set(
        ScrollViewer::vertical_scroll_bar_visibility_property(),
        ScrollBarVisibility::Disabled,
    );
    theme.set(ScrollViewer::is_deferred_scrolling_enabled_property(), false);
    theme.set(ScrollViewer::bring_into_view_on_focus_change_property(), true);
    theme.set(
        ItemsControl::items_panel_property(),
        items_panel(theme.scope(), tab_view_list_view_theme_items_panel),
    );
    theme.template(tab_view_list_view_theme_template);
    // LeftBottomBorderLineShort, RightBottomBorderLineShort
    theme.style(
        nesting()
            .class(":left-bottom-border-line-short")
            .template()
            .of::<Border>()
            .name("LeftBottomBorderLine"),
        |style| {
            style.set(Layoutable::width_property(), 2.0);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":right-bottom-border-line-short")
            .template()
            .of::<Border>()
            .name("RightBottomBorderLine"),
        |style| {
            style.set(Layoutable::width_property(), 2.0);
            Ok(())
        },
    )?;
    Ok(())
}

/// The template of `TabViewItem` of `tab_view_item_theme`.
fn tab_view_item_theme_template(t: &Template<TabViewItem>) -> Result<Ref<Control>> {
    Ok(t.make(Border::new()).name("LayoutRoot")?.template_bind(Decorator::padding_property(), TemplatedControl::padding_property()).set(Layoutable::use_layout_rounding_property(), false).child(Decorator::child_property(), t.make(Grid::new()).with(|e| { e.set_column_definitions(literal(ColumnDefinitions::parse("Auto,*,Auto"))?); Ok(()) })?
// This Path wrapped in a Canvas to prevent an infinite loop in calculating its width.

// CloseIconStates: CloseButtonVisible (TabViewItemHeaderPaddingWithCloseButton).
.children([t.make(Border::new()).name("BottomBorderLine")?.set(Grid::column_span_property(), 3).dynamic(Border::background_property(), "TabViewBorderBrush").set(Layoutable::height_property(), 1.0).set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom).control(), t.make(Path::new()).name("LeftRadiusRenderArc")?.set(Visual::is_visible_property(), false).dynamic(Shape::fill_property(), "TabViewBorderBrush").set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom).set(Layoutable::margin_property(), Thickness::new(-4.0, 0.0, 0.0, 0.0)).set(Layoutable::height_property(), 4.0).set(Layoutable::width_property(), 4.0).set(Path::data_property(), Some(literal(Geometry::parse("M4 0C4 1.19469 3.47624 2.26706 2.64582 3H0C1.65685 3 3 1.65685 3 0H4Z"))?)).control(), t.make(Path::new()).name("RightRadiusRenderArc")?.set(Grid::column_property(), 2).set(Visual::is_visible_property(), false).dynamic(Shape::fill_property(), "TabViewBorderBrush").set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom).set(Layoutable::margin_property(), Thickness::new(0.0, 0.0, -4.0, 0.0)).set(Layoutable::height_property(), 4.0).set(Layoutable::width_property(), 4.0).set(Path::data_property(), Some(literal(Geometry::parse("M0 0C0 1.19469 0.523755 2.26706 1.35418 3H4C2.34315 3 1 1.65685 1 0H0Z"))?)).control(), t.make(Canvas::new()).set(Grid::column_span_property(), 3).children([t.make(Path::new()).name("SelectedBackgroundPath")?.dynamic(Shape::fill_property(), "TabViewItemHeaderBackgroundSelected").set(Layoutable::margin_property(), Thickness::symmetric(-4.0, 0.0)).set(Visual::is_visible_property(), false).bind(Path::data_property(), path().templated_parent().prop(TabViewItem::tab_view_template_settings_property()).prop(TabViewItemTemplateSettings::tab_geometry_property()).binding()).control()]).control(), t.make(Border::new()).name("TabSeparator")?.set(Grid::column_property(), 1).set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right).set(Layoutable::width_property(), 1.0).dynamic(Border::background_property(), "TabViewItemSeparator").dynamic(Layoutable::margin_property(), "TabViewItemSeparatorMargin").control(), t.make(Border::new()).name("TabContainer")?.set(Border::background_sizing_property(), BackgroundSizing::InnerBorderEdge).set(Grid::column_property(), 1).template_bind(Border::background_property(), TemplatedControl::background_property()).template_bind(Border::border_brush_property(), TemplatedControl::border_brush_property()).template_bind(Border::border_thickness_property(), TemplatedControl::border_thickness_property()).static_resource(Decorator::padding_property(), "TabViewItemHeaderPaddingWithCloseButton")?.template_bind_with(Border::corner_radius_property(), Some(TemplatedControl::corner_radius_property().property()), Some(t.scope().converter("TopCornerRadiusFilterConverter")?), None, None).child(Decorator::child_property(), t.make(Grid::new()).with(|e| { e.set_column_definitions(literal(ColumnDefinitions::parse("Auto,*,Auto"))?); Ok(()) })?
// The tab sets the content of this presenter to its Header in code.
.children([t.make(Border::new()).name("IconColumn")?.child(Decorator::child_property(), t.make(Viewbox::new()).name("IconBox")?.dynamic(Layoutable::max_width_property(), "TabViewItemHeaderIconSize").dynamic(Layoutable::max_height_property(), "TabViewItemHeaderIconSize").dynamic(Layoutable::margin_property(), "TabViewItemHeaderIconMargin").set(Visual::is_visible_property(), false).child(Viewbox::child_property(), t.make(ContentPresenter::new()).name("IconControl")?.bind(ContentPresenter::content_property(), path().templated_parent().prop(TabViewItem::tab_view_template_settings_property()).prop(TabViewItemTemplateSettings::icon_element_property()).binding()).dynamic(ContentPresenter::foreground_property(), "TabViewItemIconForeground"))).control(), t.make(ContentPresenter::new()).name("ContentPresenter")?.set(Grid::column_property(), 1).template_bind(Layoutable::horizontal_alignment_property(), ContentControl::horizontal_content_alignment_property()).template_bind(Layoutable::vertical_alignment_property(), ContentControl::vertical_content_alignment_property()).template_bind(ContentPresenter::content_template_property(), TabViewItem::header_template_property()).template_bind(ContentPresenter::font_weight_property(), TemplatedControl::font_weight_property()).dynamic(ContentPresenter::font_size_property(), "TabViewItemHeaderFontSize").dynamic(ContentPresenter::foreground_property(), "TabViewItemHeaderForeground").control(), t.make(Button::new()).name("CloseButton")?.set(Grid::column_property(), 2).static_resource(StyledElement::theme_property(), "TabViewCloseButtonStyle")?.dynamic(Layoutable::margin_property(), "TabViewItemHeaderCloseMargin").set(InputElement::is_tab_stop_property(), false)
// E711 at TabViewItemHeaderCloseFontSize.
.content(ContentControl::content_property(), t.make(Path::new()).static_resource(Path::data_property(), "GlyphGeometryE711")?.bind(Shape::fill_property(), path().ancestor_of::<Button>(0).prop(TemplatedControl::foreground_property()).binding()).set(Shape::stretch_property(), Stretch::Uniform).dynamic(Layoutable::height_property(), "TabViewItemHeaderCloseFontSize"))?.control()])).control()])).control())
}

/// The default control theme of `TabViewItem`.
fn tab_view_item_theme(theme: &StyleBuilder) -> Result {
    theme.target::<TabViewItem>();
    theme.dynamic(TemplatedControl::background_property(), "TabViewItemHeaderBackground");
    theme.set(
        ContentControl::horizontal_content_alignment_property(),
        HorizontalAlignment::Left,
    );
    // The default of a WinUI control (FerroUI's default is Top).
    theme.set(
        ContentControl::vertical_content_alignment_property(),
        VerticalAlignment::Center,
    );
    theme.dynamic(Layoutable::min_height_property(), "TabViewItemMinHeight");
    theme.dynamic(TemplatedControl::corner_radius_property(), "OverlayCornerRadius");
    theme.dynamic(
        TemplatedControl::border_thickness_property(),
        "TabViewItemBorderThickness",
    );
    theme.dynamic(TemplatedControl::border_brush_property(), "TabViewItemBorderBrush");
    theme.template(tab_view_item_theme_template);
    // CommonStates: PointerOver
    theme.style(nesting().class(":pointerover"), |style| {
        style.style(nesting().template().of::<Border>().name("TabContainer"), |style| {
            style.dynamic(Border::background_property(), "TabViewItemHeaderBackgroundPointerOver");
            Ok(())
        })?;
        style.style(
            nesting().template().of::<ContentPresenter>().name("ContentPresenter"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "TabViewItemHeaderForegroundPointerOver",
                );
                Ok(())
            },
        )?;
        style.style(
            nesting().template().of::<ContentPresenter>().name("IconControl"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "TabViewItemIconForegroundPointerOver",
                );
                Ok(())
            },
        )?;
        style.style(nesting().template().of::<Button>().name("CloseButton"), |style| {
            style.dynamic(
                TemplatedControl::background_property(),
                "TabViewItemHeaderPointerOverCloseButtonBackground",
            );
            style.dynamic(
                TemplatedControl::foreground_property(),
                "TabViewItemHeaderPointerOverCloseButtonForeground",
            );
            Ok(())
        })?;
        style.style(nesting().template().of::<Border>().name("TabSeparator"), |style| {
            style.set(Visual::opacity_property(), 0.0);
            Ok(())
        })?;
        Ok(())
    })?;
    // Pressed
    theme.style(nesting().class(":pressed"), |style| {
        style.style(nesting().template().of::<Border>().name("TabContainer"), |style| {
            style.dynamic(Border::background_property(), "TabViewItemHeaderBackgroundPressed");
            Ok(())
        })?;
        style.style(
            nesting().template().of::<ContentPresenter>().name("ContentPresenter"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "TabViewItemHeaderForegroundPressed",
                );
                Ok(())
            },
        )?;
        style.style(
            nesting().template().of::<ContentPresenter>().name("IconControl"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "TabViewItemIconForegroundPressed",
                );
                Ok(())
            },
        )?;
        style.style(nesting().template().of::<Button>().name("CloseButton"), |style| {
            style.dynamic(
                TemplatedControl::background_property(),
                "TabViewItemHeaderPressedCloseButtonBackground",
            );
            style.dynamic(
                TemplatedControl::foreground_property(),
                "TabViewItemHeaderPressedCloseButtonForeground",
            );
            Ok(())
        })?;
        style.style(nesting().template().of::<Border>().name("TabSeparator"), |style| {
            style.set(Visual::opacity_property(), 0.0);
            Ok(())
        })?;
        Ok(())
    })?;
    // Selected (also PointerOverSelected and PressedSelected, which set the same values)
    theme.style(nesting().class(":selected"), |style| {
        // Canvas.ZIndex 20 of TabViewItem::OnIsSelectedPropertyChanged.
        style.set(Visual::z_index_property(), 20);
        style.style(nesting().template().of::<Border>().name("BottomBorderLine"), |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        })?;
        style.style(
            Selectors::or([
                nesting().template().of::<Path>().name("RightRadiusRenderArc"),
                nesting().template().of::<Path>().name("LeftRadiusRenderArc"),
                nesting().template().of::<Path>().name("SelectedBackgroundPath"),
            ]),
            |style| {
                style.set(Visual::is_visible_property(), true);
                Ok(())
            },
        )?;
        style.style(nesting().template().of::<Border>().name("TabContainer"), |style| {
            style.dynamic(Border::background_property(), "TabViewItemHeaderBackground");
            style.dynamic(Layoutable::margin_property(), "TabViewSelectedItemHeaderMargin");
            style.dynamic(Border::border_brush_property(), "TabViewSelectedItemBorderBrush");
            style.dynamic(
                Border::border_thickness_property(),
                "TabViewSelectedItemBorderThickness",
            );
            Ok(())
        })?;
        style.style(
            nesting().template().of::<ContentPresenter>().name("ContentPresenter"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "TabViewItemHeaderForegroundSelected",
                );
                style.set(ContentPresenter::font_weight_property(), FontWeight::SemiBold);
                Ok(())
            },
        )?;
        style.style(
            nesting().template().of::<ContentPresenter>().name("IconControl"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "TabViewItemIconForegroundSelected",
                );
                Ok(())
            },
        )?;
        style.style(nesting().template().of::<Button>().name("CloseButton"), |style| {
            style.dynamic(
                TemplatedControl::background_property(),
                "TabViewItemHeaderSelectedCloseButtonBackground",
            );
            style.dynamic(
                TemplatedControl::foreground_property(),
                "TabViewItemHeaderSelectedCloseButtonForeground",
            );
            Ok(())
        })?;
        Ok(())
    })?;
    // DisabledStates: Disabled (IconControl.Foreground is set twice in the source; the second
    // value, TabViewButtonForegroundDisabled, is the one in effect)
    theme.style(nesting().class(":disabled"), |style| {
        style.style(nesting().template().of::<Border>().name("TabContainer"), |style| {
            style.dynamic(Border::background_property(), "TabViewItemHeaderBackgroundDisabled");
            Ok(())
        })?;
        style.style(
            nesting().template().of::<ContentPresenter>().name("IconControl"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "TabViewButtonForegroundDisabled",
                );
                Ok(())
            },
        )?;
        style.style(
            nesting().template().of::<ContentPresenter>().name("ContentPresenter"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "TabViewItemHeaderForegroundDisabled",
                );
                Ok(())
            },
        )?;
        style.style(nesting().template().of::<Button>().name("CloseButton"), |style| {
            style.dynamic(
                TemplatedControl::background_property(),
                "TabViewItemHeaderDisabledCloseButtonBackground",
            );
            style.dynamic(
                TemplatedControl::foreground_property(),
                "TabViewItemHeaderDisabledCloseButtonForeground",
            );
            style.dynamic(
                TemplatedControl::border_brush_property(),
                "TabViewItemHeaderCloseButtonBorderBrushDisabled",
            );
            Ok(())
        })?;
        Ok(())
    })?;
    // IconStates: Icon
    theme.style(
        nesting().class(":icon").template().of::<Viewbox>().name("IconBox"),
        |style| {
            style.set(Visual::is_visible_property(), true);
            Ok(())
        },
    )?;
    // TabWidthModes: Compact
    theme.style(nesting().class(":compact"), |style| {
        style.style(nesting().template().of::<Viewbox>().name("IconBox"), |style| {
            style.set(Layoutable::margin_property(), Thickness::uniform(0.0));
            Ok(())
        })?;
        style.style(
            nesting().template().of::<ContentPresenter>().name("ContentPresenter"),
            |style| {
                style.set(Visual::is_visible_property(), false);
                Ok(())
            },
        )?;
        style.style(nesting().template().of::<Border>().name("IconColumn"), |style| {
            style.dynamic(Layoutable::width_property(), "TabViewItemHeaderIconSize");
            Ok(())
        })?;
        Ok(())
    })?;
    // CloseIconStates: CloseButtonCollapsed
    theme.style(nesting().class(":close-button-collapsed"), |style| {
        style.style(nesting().template().of::<Border>().name("TabContainer"), |style| {
            style.static_resource(
                Decorator::padding_property(),
                "TabViewItemHeaderPaddingWithoutCloseButton",
            )?;
            Ok(())
        })?;
        style.style(nesting().template().of::<Button>().name("CloseButton"), |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        })?;
        Ok(())
    })?;
    // ForegroundSet: the Foreground of the tab replaces the brushes of the states.
    theme.style(
        Selectors::or([
            nesting()
                .class(":foreground-set")
                .template()
                .of::<ContentPresenter>()
                .name("IconControl"),
            nesting()
                .class(":foreground-set")
                .template()
                .of::<ContentPresenter>()
                .name("ContentPresenter"),
        ]),
        |style| {
            style.bind(
                ContentPresenter::foreground_property(),
                path()
                    .ancestor_of::<TabViewItem>(0)
                    .prop(TemplatedControl::foreground_property())
                    .binding(),
            );
            Ok(())
        },
    )?;
    // The bottom border line beside the selected tab: LeftOfSelectedTab, RightOfSelectedTab,
    // NoBottomBorderLine.
    theme.style(
        nesting()
            .class(":left-of-selected-tab")
            .template()
            .of::<Border>()
            .name("BottomBorderLine"),
        |style| {
            style.set(Layoutable::margin_property(), Thickness::new(0.0, 0.0, 2.0, 0.0));
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":right-of-selected-tab")
            .template()
            .of::<Border>()
            .name("BottomBorderLine"),
        |style| {
            style.set(Layoutable::margin_property(), Thickness::new(2.0, 0.0, 0.0, 0.0));
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":no-bottom-border-line")
            .template()
            .of::<Border>()
            .name("BottomBorderLine"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    Ok(())
}
