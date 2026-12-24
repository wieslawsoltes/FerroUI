//! `Controls/BreadcrumbBar.xaml`, converted from XAML by `scripts/themes/xaml_to_rust.py` (#988).
//!
//! Generated: change the document or the converter and run the converter again
//! (docs/xaml-themes.md, section 10). The header of the document:
//!
//! Ported from microsoft-ui-xaml (https://github.com/microsoft/microsoft-ui-xaml),
//! commit 7e4b0c2096be402f51cc8f7d203ebf67cff183d0:
//!   controls/dev/Breadcrumb/BreadcrumbBar.xaml (DefaultBreadcrumbBarItemStyle, the implicit styles of
//!   BreadcrumbBar and BreadcrumbBarItem; its resources are Resources/BreadcrumbBar_themeresources.xaml)
//! Copyright (c) Microsoft Corporation. Licensed under the MIT License (see NOTICE.md of the crate).
//!
//! Translation notes (docs/porting/winui-theme.md, section 4):
//! - FerroUI's BreadcrumbBar and BreadcrumbBarItem are WinUI's (WinUI controls in ferroui-controls,
//!   docs/porting/winui-controls.md, section 10.11). The parts keep WinUI's names.
//! - The ItemsRepeater PART_ItemsRepeater is a BreadcrumbBarPanel, the port of BreadcrumbLayout,
//!   whose children the bar realizes. AutomationProperties.LandmarkType Navigation and IsTabStop
//!   False are kept.
//! - The Grid PART_LayoutRoot of the item, with its corner radius and the padding of the drop-down
//!   state, is a Border around the Grid of the two columns. The width * of PART_ContentColumn in the
//!   drop-down state is left out: the drop-down item has no chevron, and its border fills the width.
//! - The Flyout PART_EllipsisFlyout of the resources of the template is a Popup (light dismiss,
//!   below the item, which the item sets as its target) with the border and the scroll viewer of its
//!   FlyoutPresenterStyle; its content, an ItemsRepeater with a StackLayout that WinUI creates in
//!   code, is the StackPanel PART_EllipsisItemsRepeater, which the item fills.
//! - The visual states are the pseudo-classes the item sets. ItemTypeStates: EllipsisDropDown is
//!   :ellipsisdropdown. InlineItemTypeStates: DefaultRTL is :defaultrtl, LastItem :lastitem,
//!   Ellipsis :ellipsis, EllipsisRTL :ellipsisrtl. EllipsisDropDownItemCommonStates: PointerOver is
//!   :dropdownpointerover, Pressed :dropdownpressed, Disabled :dropdowndisabled. The Inline, Default
//!   and Normal states set nothing; the PointerUpThemeAnimation of Normal is left out.
//! - The inline Button.Style of PART_ItemButton is the control theme BreadcrumbBarItemButtonStyle.
//!   Its CommonStates are the :pointerover, :pressed and :disabled of the button; the Current
//!   states (the last item) are left out, as the last item collapses its button, and so are Focus
//!   and CurrentFocus, which no code sets.
//! - x:DeferLoadStrategy, ContentTransitions, IsTextScaleFactorEnabled, FocusVisualMargin and
//!   Control.IsTemplateFocusTarget are left out. UseSystemFocusVisuals is the focus adorner
//!   (section 4.6); IsTabStop True is Focusable. Visibility setters are IsVisible.
//! - LineHeight 20 of the content presenters is kept.

#![allow(unused_imports, clippy::all)]

use crate::rust_theme::prelude::*;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::input::InputElement;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::layout::Layoutable;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::BackgroundSizing;
use ferroui_base::media::FontWeight;
use ferroui_base::StyledElement;
use ferroui_base::Thickness;
use ferroui_base::Visual;
use ferroui_controls::automation::peers::AutomationLandmarkType;
use ferroui_controls::automation::AccessibilityView;
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::primitives::BreadcrumbBarPanel;
use ferroui_controls::primitives::Popup;
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::Border;
use ferroui_controls::BreadcrumbBar;
use ferroui_controls::BreadcrumbBarItem;
use ferroui_controls::Button;
use ferroui_controls::ColumnDefinitions;
use ferroui_controls::ContentControl;
use ferroui_controls::Control;
use ferroui_controls::Decorator;
use ferroui_controls::Grid;
use ferroui_controls::Panel;
use ferroui_controls::PlacementMode;
use ferroui_controls::ScrollViewer;
use ferroui_controls::StackPanel;
use ferroui_controls::TextBlock;
use ferroui_markup_xaml::rust_theme::class;
use ferroui_markup_xaml::rust_theme::focus_adorner;
use ferroui_markup_xaml::rust_theme::named;
use ferroui_markup_xaml::rust_theme::type_key;

/// Adds the resources of the document to `resources`.
pub(crate) fn merge(resources: &Resources) -> Result {
    // The Button.Style of PART_ItemButton.
    resources.control_theme("BreadcrumbBarItemButtonStyle", breadcrumb_bar_item_button_style);
    // DefaultBreadcrumbBarItemStyle, the implicit style of BreadcrumbBarItem.
    // WinUI: DefaultBreadcrumbBarItemStyle
    resources.control_theme(type_key::<BreadcrumbBarItem>(), breadcrumb_bar_item_theme);
    // The implicit style of BreadcrumbBar.
    resources.control_theme(type_key::<BreadcrumbBar>(), breadcrumb_bar_theme);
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

/// The template of `Button` of `breadcrumb_bar_item_button_style`.
fn breadcrumb_bar_item_button_style_template(t: &Template<Button>) -> Result<Ref<Control>> {
    Ok(t.make(Grid::new())
        .template_bind(Panel::background_property(), TemplatedControl::background_property())
        .children([t
            .make(ContentPresenter::new())
            .name("PART_ContentPresenter")?
            .template_bind(
                ContentPresenter::border_brush_property(),
                TemplatedControl::border_brush_property(),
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
                ContentPresenter::padding_property(),
                TemplatedControl::padding_property(),
            )
            .template_bind(
                ContentPresenter::horizontal_content_alignment_property(),
                ContentControl::horizontal_content_alignment_property(),
            )
            .template_bind(
                ContentPresenter::vertical_content_alignment_property(),
                ContentControl::vertical_content_alignment_property(),
            )
            .control()])
        .control())
}

/// `BreadcrumbBarItemButtonStyle`: a control theme of `Button`.
fn breadcrumb_bar_item_button_style(theme: &StyleBuilder) -> Result {
    theme.target::<Button>();
    theme.dynamic(
        TemplatedControl::foreground_property(),
        "BreadcrumbBarNormalForegroundBrush",
    );
    theme.dynamic(TemplatedControl::border_brush_property(), "BreadcrumbBarBorderBrush");
    theme.dynamic(TemplatedControl::background_property(), "BreadcrumbBarBackgroundBrush");
    theme.set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Left);
    theme.set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center);
    theme.dynamic(
        TemplatedControl::font_family_property(),
        "ContentControlThemeFontFamily",
    );
    theme.set(TemplatedControl::font_weight_property(), FontWeight::Normal);
    theme.dynamic(TemplatedControl::font_size_property(), "BreadcrumbBarItemThemeFontSize");
    theme.set(TemplatedControl::padding_property(), Thickness::uniform(0.0));
    theme.template(breadcrumb_bar_item_button_style_template);
    // CommonStates: PointerOver
    theme.style(
        nesting()
            .class(":pointerover")
            .template()
            .of::<ContentPresenter>()
            .name("PART_ContentPresenter"),
        |style| {
            style.dynamic(
                ContentPresenter::foreground_property(),
                "BreadcrumbBarHoverForegroundBrush",
            );
            style.dynamic(ContentPresenter::background_property(), "BreadcrumbBarBackgroundBrush");
            style.dynamic(ContentPresenter::border_brush_property(), "BreadcrumbBarBorderBrush");
            Ok(())
        },
    )?;
    // CommonStates: Pressed
    theme.style(
        nesting()
            .class(":pressed")
            .template()
            .of::<ContentPresenter>()
            .name("PART_ContentPresenter"),
        |style| {
            style.dynamic(
                ContentPresenter::foreground_property(),
                "BreadcrumbBarPressedForegroundBrush",
            );
            style.dynamic(ContentPresenter::background_property(), "BreadcrumbBarBackgroundBrush");
            style.dynamic(ContentPresenter::border_brush_property(), "BreadcrumbBarBorderBrush");
            Ok(())
        },
    )?;
    // CommonStates: Disabled
    theme.style(
        nesting()
            .class(":disabled")
            .template()
            .of::<ContentPresenter>()
            .name("PART_ContentPresenter"),
        |style| {
            style.dynamic(
                ContentPresenter::foreground_property(),
                "BreadcrumbBarDisabledForegroundBrush",
            );
            Ok(())
        },
    )?;
    Ok(())
}

/// The focus adorner of `breadcrumb_bar_item_theme`.
fn breadcrumb_bar_item_theme_focus_adorner(t: &Template<Control>) -> Result<Ref<Control>> {
    Ok(t.make(Border::new())
        .set(Border::border_thickness_property(), Thickness::uniform(2.0))
        .dynamic(Border::border_brush_property(), "SystemControlFocusVisualPrimaryBrush")
        .dynamic(Border::corner_radius_property(), "ControlCornerRadius")
        .child(
            Decorator::child_property(),
            t.make(Border::new())
                .set(Border::border_thickness_property(), Thickness::uniform(1.0))
                .dynamic(
                    Border::border_brush_property(),
                    "SystemControlFocusVisualSecondaryBrush",
                )
                .dynamic(Border::corner_radius_property(), "ControlCornerRadius"),
        )
        .control())
}

/// The template of `BreadcrumbBarItem` of `breadcrumb_bar_item_theme`.
fn breadcrumb_bar_item_theme_template(t: &Template<BreadcrumbBarItem>) -> Result<Ref<Control>> {
    Ok(t.make(Border::new())
        .name("PART_LayoutRoot")?
        .template_bind(
            Border::corner_radius_property(),
            TemplatedControl::corner_radius_property(),
        )
        .child(
            Decorator::child_property(),
            t.make(Grid::new())
                .with(|e| {
                    e.set_column_definitions(literal(ColumnDefinitions::parse("Auto,Auto"))?);
                    Ok(())
                })?
                // ContentPresenter to be shown only when the rendered item is the Current Item
                // ContentPresenter to be shown only when the rendered item is a drop down Item
                // TextBlock that contains the chevron icon
                // The Flyout PART_EllipsisFlyout with its FlyoutPresenterStyle.
                .children([
                    t.make(Button::new())
                        .name("PART_ItemButton")?
                        .static_resource(StyledElement::theme_property(), "BreadcrumbBarItemButtonStyle")?
                        .set(
                            AutomationProperties::accessibility_view_property(),
                            AccessibilityView::Raw,
                        )
                        .template_bind(
                            TemplatedControl::background_property(),
                            TemplatedControl::background_property(),
                        )
                        .template_bind(
                            TemplatedControl::border_brush_property(),
                            TemplatedControl::border_brush_property(),
                        )
                        .template_bind(
                            TemplatedControl::border_thickness_property(),
                            TemplatedControl::border_thickness_property(),
                        )
                        .template_bind(
                            TemplatedControl::corner_radius_property(),
                            TemplatedControl::corner_radius_property(),
                        )
                        .template_bind(
                            TemplatedControl::foreground_property(),
                            TemplatedControl::foreground_property(),
                        )
                        .set(InputElement::focusable_property(), false)
                        .set(TemplatedControl::padding_property(), Thickness::symmetric(1.0, 3.0))
                        // This is the Button Content
                        .content(
                            ContentControl::content_property(),
                            t.make(Grid::new())
                                .set(
                                    AutomationProperties::accessibility_view_property(),
                                    AccessibilityView::Raw,
                                )
                                .children([
                                    t.make(ContentPresenter::new())
                                        .name("PART_ItemContentPresenter")?
                                        .set(
                                            AutomationProperties::accessibility_view_property(),
                                            AccessibilityView::Raw,
                                        )
                                        .template_bind(
                                            ContentPresenter::content_property(),
                                            ContentControl::content_property(),
                                        )
                                        .template_bind(
                                            ContentPresenter::content_template_property(),
                                            ContentControl::content_template_property(),
                                        )
                                        .template_bind(
                                            ContentPresenter::font_family_property(),
                                            TemplatedControl::font_family_property(),
                                        )
                                        .template_bind(
                                            ContentPresenter::font_size_property(),
                                            TemplatedControl::font_size_property(),
                                        )
                                        .template_bind(
                                            ContentPresenter::font_weight_property(),
                                            TemplatedControl::font_weight_property(),
                                        )
                                        .template_bind(
                                            ContentPresenter::horizontal_content_alignment_property(),
                                            ContentControl::horizontal_content_alignment_property(),
                                        )
                                        .template_bind(
                                            ContentPresenter::vertical_content_alignment_property(),
                                            ContentControl::vertical_content_alignment_property(),
                                        )
                                        .set(ContentPresenter::line_height_property(), 20.0)
                                        .control(),
                                    t.make(TextBlock::new())
                                        .name("PART_EllipsisTextBlock")?
                                        .set(
                                            AutomationProperties::accessibility_view_property(),
                                            AccessibilityView::Raw,
                                        )
                                        .dynamic(TextBlock::font_family_property(), "SymbolThemeFontFamily")
                                        .template_bind(
                                            TextBlock::font_size_property(),
                                            TemplatedControl::font_size_property(),
                                        )
                                        .set(TextBlock::padding_property(), Thickness::uniform(3.0))
                                        .set(TextBlock::text_property(), Some(String::from("")))
                                        .set(Visual::is_visible_property(), false)
                                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Stretch)
                                        .control(),
                                ]),
                        )?
                        .control(),
                    t.make(ContentPresenter::new())
                        .name("PART_LastItemContentPresenter")?
                        .set(
                            AutomationProperties::accessibility_view_property(),
                            AccessibilityView::Raw,
                        )
                        .set(Visual::is_visible_property(), false)
                        .template_bind(
                            ContentPresenter::background_property(),
                            TemplatedControl::background_property(),
                        )
                        .template_bind(ContentPresenter::content_property(), ContentControl::content_property())
                        .template_bind(
                            ContentPresenter::content_template_property(),
                            ContentControl::content_template_property(),
                        )
                        .template_bind(
                            ContentPresenter::font_family_property(),
                            TemplatedControl::font_family_property(),
                        )
                        .template_bind(
                            ContentPresenter::font_size_property(),
                            TemplatedControl::font_size_property(),
                        )
                        .template_bind(
                            ContentPresenter::font_weight_property(),
                            TemplatedControl::font_weight_property(),
                        )
                        .dynamic(
                            ContentPresenter::foreground_property(),
                            "BreadcrumbBarCurrentNormalForegroundBrush",
                        )
                        .template_bind(
                            ContentPresenter::horizontal_content_alignment_property(),
                            ContentControl::horizontal_content_alignment_property(),
                        )
                        .set(ContentPresenter::line_height_property(), 20.0)
                        .set(ContentPresenter::padding_property(), Thickness::symmetric(1.0, 3.0))
                        .template_bind(
                            ContentPresenter::vertical_content_alignment_property(),
                            ContentControl::vertical_content_alignment_property(),
                        )
                        .template_bind(
                            ContentPresenter::corner_radius_property(),
                            TemplatedControl::corner_radius_property(),
                        )
                        .control(),
                    t.make(ContentPresenter::new())
                        .name("PART_EllipsisDropDownItemContentPresenter")?
                        .set(
                            AutomationProperties::accessibility_view_property(),
                            AccessibilityView::Raw,
                        )
                        .set(Visual::is_visible_property(), false)
                        .template_bind(ContentPresenter::content_property(), ContentControl::content_property())
                        .template_bind(
                            ContentPresenter::content_template_property(),
                            ContentControl::content_template_property(),
                        )
                        .template_bind(
                            Layoutable::horizontal_alignment_property(),
                            ContentControl::horizontal_content_alignment_property(),
                        )
                        .set(
                            ContentPresenter::horizontal_content_alignment_property(),
                            HorizontalAlignment::Stretch,
                        )
                        .set(ContentPresenter::font_weight_property(), FontWeight::Normal)
                        .template_bind(
                            Layoutable::vertical_alignment_property(),
                            ContentControl::vertical_content_alignment_property(),
                        )
                        .control(),
                    t.make(TextBlock::new())
                        .name("PART_ChevronTextBlock")?
                        .set(
                            AutomationProperties::accessibility_view_property(),
                            AccessibilityView::Raw,
                        )
                        .set(Grid::column_property(), 1)
                        .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Center)
                        .dynamic(TextBlock::font_family_property(), "SymbolThemeFontFamily")
                        .dynamic(TextBlock::font_size_property(), "BreadcrumbBarChevronFontSize")
                        .dynamic(TextBlock::foreground_property(), "BreadcrumbBarNormalForegroundBrush")
                        .dynamic(TextBlock::text_property(), "BreadcrumbBarChevronLeftToRight")
                        .dynamic(TextBlock::padding_property(), "BreadcrumbBarChevronPadding")
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center)
                        .control(),
                    t.make(Popup::new())
                        .name("PART_EllipsisFlyout")?
                        .set(Popup::placement_property(), PlacementMode::Bottom)
                        .set(Popup::is_light_dismiss_enabled_property(), true)
                        .child(
                            Popup::child_property(),
                            t.make(Border::new())
                                .dynamic(
                                    Border::background_property(),
                                    "BreadcrumbBarEllipsisFlyoutPresenterBackground",
                                )
                                .dynamic(
                                    Border::border_brush_property(),
                                    "BreadcrumbBarEllipsisFlyoutPresenterBorderBrush",
                                )
                                .dynamic(
                                    Border::border_thickness_property(),
                                    "BreadcrumbBarEllipsisFlyoutPresenterBorderThemeThickness",
                                )
                                .set(Decorator::padding_property(), Thickness::symmetric(0.0, 2.0))
                                .dynamic(Layoutable::max_width_property(), "FlyoutThemeMaxWidth")
                                .set(Layoutable::min_height_property(), 40.0)
                                .dynamic(Border::corner_radius_property(), "OverlayCornerRadius")
                                .set(Border::background_sizing_property(), BackgroundSizing::InnerBorderEdge)
                                .child(
                                    Decorator::child_property(),
                                    t.make(ScrollViewer::new())
                                        .name("FlyoutPresenterScrollViewer")?
                                        .set(
                                            AutomationProperties::accessibility_view_property(),
                                            AccessibilityView::Raw,
                                        )
                                        .set(
                                            ScrollViewer::horizontal_scroll_bar_visibility_property(),
                                            ScrollBarVisibility::Disabled,
                                        )
                                        .set(
                                            ScrollViewer::vertical_scroll_bar_visibility_property(),
                                            ScrollBarVisibility::Auto,
                                        )
                                        .content(
                                            ContentControl::content_property(),
                                            t.make(StackPanel::new()).name("PART_EllipsisItemsRepeater")?.set(
                                                Layoutable::horizontal_alignment_property(),
                                                HorizontalAlignment::Stretch,
                                            ),
                                        )?,
                                ),
                        )
                        .control(),
                ]),
        )
        .control())
}

/// The default control theme of `BreadcrumbBarItem`.
fn breadcrumb_bar_item_theme(theme: &StyleBuilder) -> Result {
    theme.target::<BreadcrumbBarItem>();
    theme.dynamic(TemplatedControl::background_property(), "BreadcrumbBarBackgroundBrush");
    theme.dynamic(TemplatedControl::border_brush_property(), "BreadcrumbBarBorderBrush");
    theme.dynamic(
        TemplatedControl::font_family_property(),
        "ContentControlThemeFontFamily",
    );
    theme.dynamic(TemplatedControl::font_size_property(), "BreadcrumbBarItemThemeFontSize");
    theme.dynamic(TemplatedControl::font_weight_property(), "BreadcrumbBarItemFontWeight");
    theme.dynamic(TemplatedControl::foreground_property(), "BreadcrumbBarForegroundBrush");
    theme.set(
        Layoutable::horizontal_alignment_property(),
        HorizontalAlignment::Stretch,
    );
    theme.set(
        ContentControl::horizontal_content_alignment_property(),
        HorizontalAlignment::Stretch,
    );
    theme.set(InputElement::focusable_property(), true);
    theme.set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center);
    theme.set(
        ContentControl::vertical_content_alignment_property(),
        VerticalAlignment::Center,
    );
    theme.dynamic(TemplatedControl::corner_radius_property(), "ControlCornerRadius");
    theme.set(
        Control::focus_adorner_property(),
        Some(focus_adorner(theme.scope(), breadcrumb_bar_item_theme_focus_adorner)),
    );
    theme.template(breadcrumb_bar_item_theme_template);
    // ItemTypeStates: EllipsisDropDown
    theme.style(nesting().class(":ellipsisdropdown"), |style| {
        style.style(nesting().template().of::<Button>().name("PART_ItemButton"), |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        })?;
        style.style(
            nesting().template().of::<TextBlock>().name("PART_ChevronTextBlock"),
            |style| {
                style.set(Visual::is_visible_property(), false);
                Ok(())
            },
        )?;
        style.style(
            nesting()
                .template()
                .of::<ContentPresenter>()
                .name("PART_EllipsisDropDownItemContentPresenter"),
            |style| {
                style.set(Visual::is_visible_property(), true);
                Ok(())
            },
        )?;
        style.style(nesting().template().of::<Border>().name("PART_LayoutRoot"), |style| {
            style.dynamic(
                Border::background_property(),
                "BreadcrumbBarEllipsisDropDownItemBackground",
            );
            style.set(Decorator::padding_property(), Thickness::new(11.0, 7.0, 11.0, 9.0));
            style.set(Layoutable::margin_property(), Thickness::symmetric(5.0, 3.0));
            Ok(())
        })?;
        Ok(())
    })?;
    // EllipsisDropDownItemCommonStates: PointerOver
    theme.style(nesting().class(":dropdownpointerover"), |style| {
        style.style(nesting().template().of::<Border>().name("PART_LayoutRoot"), |style| {
            style.dynamic(
                Border::background_property(),
                "BreadcrumbBarEllipsisDropDownItemBackgroundPointerOver",
            );
            Ok(())
        })?;
        style.style(
            nesting()
                .template()
                .of::<ContentPresenter>()
                .name("PART_EllipsisDropDownItemContentPresenter"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "BreadcrumbBarEllipsisDropDownItemForegroundPointerOver",
                );
                Ok(())
            },
        )?;
        Ok(())
    })?;
    // EllipsisDropDownItemCommonStates: Pressed
    theme.style(nesting().class(":dropdownpressed"), |style| {
        style.style(nesting().template().of::<Border>().name("PART_LayoutRoot"), |style| {
            style.dynamic(
                Border::background_property(),
                "BreadcrumbBarEllipsisDropDownItemBackgroundPressed",
            );
            Ok(())
        })?;
        style.style(
            nesting()
                .template()
                .of::<ContentPresenter>()
                .name("PART_EllipsisDropDownItemContentPresenter"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "BreadcrumbBarEllipsisDropDownItemForegroundPressed",
                );
                Ok(())
            },
        )?;
        Ok(())
    })?;
    // EllipsisDropDownItemCommonStates: Disabled
    theme.style(nesting().class(":dropdowndisabled"), |style| {
        style.style(nesting().template().of::<Border>().name("PART_LayoutRoot"), |style| {
            style.dynamic(
                Border::background_property(),
                "BreadcrumbBarEllipsisDropDownItemBackgroundDisabled",
            );
            Ok(())
        })?;
        style.style(
            nesting()
                .template()
                .of::<ContentPresenter>()
                .name("PART_EllipsisDropDownItemContentPresenter"),
            |style| {
                style.dynamic(
                    ContentPresenter::foreground_property(),
                    "BreadcrumbBarEllipsisDropDownItemForegroundDisabled",
                );
                Ok(())
            },
        )?;
        Ok(())
    })?;
    // InlineItemTypeStates: DefaultRTL
    theme.style(
        nesting()
            .class(":defaultrtl")
            .template()
            .of::<TextBlock>()
            .name("PART_ChevronTextBlock"),
        |style| {
            style.dynamic(TextBlock::text_property(), "BreadcrumbBarChevronRightToLeft");
            Ok(())
        },
    )?;
    // InlineItemTypeStates: LastItem
    theme.style(nesting().class(":lastitem"), |style| {
        style.style(nesting().template().of::<Button>().name("PART_ItemButton"), |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        })?;
        style.style(
            nesting().template().of::<TextBlock>().name("PART_ChevronTextBlock"),
            |style| {
                style.set(Visual::is_visible_property(), false);
                Ok(())
            },
        )?;
        style.style(
            nesting()
                .template()
                .of::<ContentPresenter>()
                .name("PART_LastItemContentPresenter"),
            |style| {
                style.set(Visual::is_visible_property(), true);
                Ok(())
            },
        )?;
        Ok(())
    })?;
    // InlineItemTypeStates: Ellipsis
    theme.style(nesting().class(":ellipsis"), |style| {
        style.style(
            nesting().template().of::<TextBlock>().name("PART_EllipsisTextBlock"),
            |style| {
                style.set(Visual::is_visible_property(), true);
                Ok(())
            },
        )?;
        style.style(
            nesting()
                .template()
                .of::<ContentPresenter>()
                .name("PART_ItemContentPresenter"),
            |style| {
                style.set(Visual::is_visible_property(), false);
                Ok(())
            },
        )?;
        Ok(())
    })?;
    // InlineItemTypeStates: EllipsisRTL
    theme.style(nesting().class(":ellipsisrtl"), |style| {
        style.style(
            nesting().template().of::<TextBlock>().name("PART_EllipsisTextBlock"),
            |style| {
                style.set(Visual::is_visible_property(), true);
                Ok(())
            },
        )?;
        style.style(
            nesting()
                .template()
                .of::<ContentPresenter>()
                .name("PART_ItemContentPresenter"),
            |style| {
                style.set(Visual::is_visible_property(), false);
                Ok(())
            },
        )?;
        style.style(
            nesting().template().of::<TextBlock>().name("PART_ChevronTextBlock"),
            |style| {
                style.dynamic(TextBlock::text_property(), "BreadcrumbBarChevronRightToLeft");
                Ok(())
            },
        )?;
        Ok(())
    })?;
    Ok(())
}

/// The template of `BreadcrumbBar` of `breadcrumb_bar_theme`.
fn breadcrumb_bar_theme_template(t: &Template<BreadcrumbBar>) -> Result<Ref<Control>> {
    Ok(t.make(BreadcrumbBarPanel::new()).name("PART_ItemsRepeater")?.control())
}

/// The default control theme of `BreadcrumbBar`.
fn breadcrumb_bar_theme(theme: &StyleBuilder) -> Result {
    theme.target::<BreadcrumbBar>();
    theme.set(
        AutomationProperties::landmark_type_property(),
        Some(AutomationLandmarkType::Navigation),
    );
    theme.set(InputElement::is_tab_stop_property(), false);
    theme.template(breadcrumb_bar_theme_template);
    Ok(())
}
