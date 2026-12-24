//! `Controls/AnnotatedScrollBar.xaml`, converted from XAML by `scripts/themes/xaml_to_rust.py` (#988).
//!
//! Generated: change the document or the converter and run the converter again
//! (docs/xaml-themes.md, section 10). The header of the document:
//!
//! Ported from microsoft-ui-xaml (https://github.com/microsoft/microsoft-ui-xaml),
//! commit 7e4b0c2096be402f51cc8f7d203ebf67cff183d0:
//!   controls/dev/AnnotatedScrollBar/AnnotatedScrollBar.xaml and the ScrollButtonStyle of
//!   AnnotatedScrollBar_themeresources.xaml (its other resources are
//!   Resources/AnnotatedScrollBar_themeresources.xaml)
//! Copyright (c) Microsoft Corporation. Licensed under the MIT License (see NOTICE.md of the crate).
//!
//! Translation notes (docs/porting/winui-theme.md, section 4; docs/porting/winui-controls.md,
//! section 10.13):
//! - The parts are WinUI's: PART_RootGrid, PART_VerticalIncrementRepeatButton, PART_VerticalGrid,
//!   PART_LabelsGrid, PART_ToolTipRail, PART_DetailLabelToolTip, PART_TooltipContentPresenter,
//!   PART_VerticalThumbGhost, PART_VerticalThumb and PART_VerticalDecrementRepeatButton.
//! - The detail label is the tip of PART_ToolTipRail (ToolTip.Tip); the bar opens it with
//!   ToolTip.IsOpen and places it with ToolTip.HorizontalOffset and ToolTip.VerticalOffset, so the
//!   service of the rail is off (WinUI's bar closes a tip it did not open the same way).
//! - The glyphs of the buttons (EDDB, EDDC at ScrollButtonFontSize) are the paths of Glyphs.xaml,
//!   filled with the foreground of the button.
//! - ScrollButtonStyle is a control theme here: the foreground of its states is the foreground of
//!   the button, which the glyph follows (WinUI animates the foreground of its ContentPresenter).
//! - IsTapEnabled is left out (FerroUI's elements have no such switch); HorizontalTextAlignment is
//!   TextAlignment.

#![allow(unused_imports, clippy::all)]

use crate::rust_theme::prelude::*;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::input::InputElement;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::layout::Layoutable;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::Brush;
use ferroui_base::media::Stretch;
use ferroui_base::media::TextAlignment;
use ferroui_base::media::TextWrapping;
use ferroui_base::StyledElement;
use ferroui_base::Thickness;
use ferroui_base::Visual;
use ferroui_controls::automation::AccessibilityView;
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::shapes::Path;
use ferroui_controls::shapes::Shape;
use ferroui_controls::AnnotatedScrollBar;
use ferroui_controls::AnnotatedScrollBarLabel;
use ferroui_controls::Border;
use ferroui_controls::ContentControl;
use ferroui_controls::Control;
use ferroui_controls::Decorator;
use ferroui_controls::Grid;
use ferroui_controls::Panel;
use ferroui_controls::PlacementMode;
use ferroui_controls::RepeatButton;
use ferroui_controls::RowDefinitions;
use ferroui_controls::TextBlock;
use ferroui_controls::ToolTip;
use ferroui_markup_xaml::rust_theme::class;
use ferroui_markup_xaml::rust_theme::data_template;
use ferroui_markup_xaml::rust_theme::data_template_of;
use ferroui_markup_xaml::rust_theme::type_key;

/// Adds the resources of the document to `resources`.
pub(crate) fn merge(resources: &Resources) -> Result {
    resources.control_theme("ScrollButtonStyle", scroll_button_style);
    resources.control_theme("DefaultAnnotatedScrollBarStyle", default_annotated_scroll_bar_style);
    resources.control_theme(type_key::<AnnotatedScrollBar>(), annotated_scroll_bar_theme);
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

/// The template of `RepeatButton` of `scroll_button_style`.
fn scroll_button_style_template(t: &Template<RepeatButton>) -> Result<Ref<Control>> {
    Ok(t.make(ContentPresenter::new())
        .name("ContentPresenter")
        .template_bind(
            ContentPresenter::background_property(),
            TemplatedControl::background_property(),
        )
        .template_bind(
            ContentPresenter::background_sizing_property(),
            TemplatedControl::background_sizing_property(),
        )
        .template_bind(
            ContentPresenter::border_brush_property(),
            TemplatedControl::border_brush_property(),
        )
        .template_bind(
            ContentPresenter::border_thickness_property(),
            TemplatedControl::border_thickness_property(),
        )
        .template_bind(
            ContentPresenter::foreground_property(),
            TemplatedControl::foreground_property(),
        )
        .template_bind(ContentPresenter::content_property(), ContentControl::content_property())
        .template_bind(
            ContentPresenter::content_template_property(),
            ContentControl::content_template_property(),
        )
        .template_bind(
            ContentPresenter::padding_property(),
            TemplatedControl::padding_property(),
        )
        .template_bind(
            ContentPresenter::corner_radius_property(),
            TemplatedControl::corner_radius_property(),
        )
        .template_bind(
            ContentPresenter::horizontal_content_alignment_property(),
            ContentControl::horizontal_content_alignment_property(),
        )
        .template_bind(
            ContentPresenter::vertical_content_alignment_property(),
            ContentControl::vertical_content_alignment_property(),
        )
        .set(
            AutomationProperties::accessibility_view_property(),
            AccessibilityView::Raw,
        )
        .control())
}

/// `ScrollButtonStyle`: a control theme of `RepeatButton`.
fn scroll_button_style(theme: &StyleBuilder) -> Result {
    theme.target::<RepeatButton>();
    theme.based_on("DefaultRepeatButtonStyle")?;
    theme.set(Layoutable::min_width_property(), 16.0);
    theme.set(Layoutable::min_height_property(), 16.0);
    theme.dynamics(&[
        (
            TemplatedControl::background_property().property(),
            "ScrollButtonBackground",
        ),
        (
            TemplatedControl::foreground_property().property(),
            "ScrollButtonForeground",
        ),
        (
            TemplatedControl::border_brush_property().property(),
            "ScrollButtonBorderBrush",
        ),
        (
            TemplatedControl::border_thickness_property().property(),
            "ScrollButtonStyleBorderThickness",
        ),
        (
            TemplatedControl::corner_radius_property().property(),
            "ControlCornerRadius",
        ),
        (
            TemplatedControl::font_family_property().property(),
            "SymbolThemeFontFamily",
        ),
    ]);
    theme.set(TemplatedControl::font_size_property(), 8.0);
    theme.template(scroll_button_style_template);
    theme.style_dynamics(
        nesting().class(":pointerover"),
        &[(
            TemplatedControl::foreground_property().property(),
            "ScrollButtonForegroundPointerOver",
        )],
    );
    theme.style_dynamics(
        nesting().class(":pressed"),
        &[(
            TemplatedControl::foreground_property().property(),
            "ScrollButtonForegroundPressed",
        )],
    );
    theme.style_dynamics(
        nesting().class(":disabled"),
        &[(
            TemplatedControl::foreground_property().property(),
            "ScrollButtonForegroundDisabled",
        )],
    );
    Ok(())
}

/// A data template of `default_annotated_scroll_bar_style`.
fn default_annotated_scroll_bar_style_data_template(t: &Template<Control>) -> Result<Ref<Control>> {
    Ok(t.make(Border::new())
        .static_resource(Layoutable::min_width_property(), "LabelsGridMinWidth")
        .child(
            Decorator::child_property(),
            t.make(TextBlock::new())
                .set(Layoutable::margin_property(), Thickness::new(0.0, -5.0, 0.0, -2.0))
                .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right)
                .set(TextBlock::text_alignment_property(), TextAlignment::Right)
                .static_resource(StyledElement::theme_property(), "BodyTextBlockStyle")
                .set(
                    AutomationProperties::accessibility_view_property(),
                    AccessibilityView::Raw,
                )
                .bind(
                    TextBlock::text_property(),
                    path().member::<AnnotatedScrollBarLabel>("Content").binding(),
                )
                .set(TextBlock::text_wrapping_property(), TextWrapping::NoWrap),
        )
        .control())
}

/// A data template of `template`.
fn template_data_template(t: &Template<Control>) -> Result<Ref<Control>> {
    Ok(t.make(Border::new())
        .child(
            Decorator::child_property(),
            t.make(TextBlock::new())
                .set(Layoutable::margin_property(), Thickness::new(0.0, 0.0, 0.0, 2.0))
                .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right)
                .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center)
                .static_resource(StyledElement::theme_property(), "BaseTextBlockStyle")
                .set(
                    AutomationProperties::accessibility_view_property(),
                    AccessibilityView::Raw,
                )
                .bind(TextBlock::text_property(), path().binding())
                .set(TextBlock::text_wrapping_property(), TextWrapping::WrapWithOverflow),
        )
        .control())
}

/// The template of `AnnotatedScrollBar` of `default_annotated_scroll_bar_style`.
fn default_annotated_scroll_bar_style_template(t: &Template<AnnotatedScrollBar>) -> Result<Ref<Control>> {
    Ok(t.make(Grid::new())
        .name("PART_RootGrid")
        .with(|e| {
            e.set_row_definitions(literal(RowDefinitions::parse("Auto,*,Auto"))?);
            Ok(())
        })?
        .children([
            t.make(RepeatButton::new())
                .name("PART_VerticalIncrementRepeatButton")
                .set(Grid::row_property(), 0)
                .static_resource(StyledElement::theme_property(), "ScrollButtonStyle")
                .set(
                    AutomationProperties::accessibility_view_property(),
                    AccessibilityView::Raw,
                )
                .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right)
                .set(InputElement::is_tab_stop_property(), false)
                .content(
                    ContentControl::content_property(),
                    t.make(Path::new())
                        .name("PART_VerticalIncrementRepeatIcon")
                        .static_resource(Path::data_property(), "GlyphGeometryEDDB")
                        .bind(
                            Shape::fill_property(),
                            path()
                                .ancestor_of::<RepeatButton>(0)
                                .prop(TemplatedControl::foreground_property())
                                .binding(),
                        )
                        .set(Shape::stretch_property(), Stretch::Uniform)
                        .static_resource(Layoutable::width_property(), "ScrollButtonFontSize"),
                )
                .control(),
            t.make(Grid::new())
                .name("PART_VerticalGrid")
                .set(Grid::row_property(), 1)
                .children([
                    t.make(Grid::new())
                        .name("PART_LabelsGrid")
                        .set(
                            Panel::background_property(),
                            Some(literal(Brush::parse("Transparent"))?),
                        )
                        .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Center)
                        .static_resource(Layoutable::min_width_property(), "LabelsGridMinWidth")
                        .control(),
                    t.make(Border::new())
                        .name("PART_ToolTipRail")
                        .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right)
                        .set(Layoutable::width_property(), 1.0)
                        .set(ToolTip::service_enabled_property(), false)
                        .set(ToolTip::placement_property(), PlacementMode::Top)
                        .content(
                            ToolTip::tip_property(),
                            t.make(ToolTip::new())
                                .name("PART_DetailLabelToolTip")
                                .static_resource(Layoutable::max_width_property(), "AnnotatedScrollBarTooltipMaxWidth")
                                .static_resource(
                                    Layoutable::min_height_property(),
                                    "AnnotatedScrollBarTooltipMinHeight",
                                )
                                .set(
                                    ContentControl::vertical_content_alignment_property(),
                                    VerticalAlignment::Center,
                                )
                                .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right)
                                .content(
                                    ContentControl::content_property(),
                                    t.make(ContentPresenter::new())
                                        .name("PART_TooltipContentPresenter")
                                        .set(
                                            ContentPresenter::content_template_property(),
                                            Some(data_template(t.scope(), template_data_template)),
                                        ),
                                ),
                        )
                        .control(),
                    t.make(Border::new())
                        .name("PART_VerticalThumbGhost")
                        .set(Visual::is_visible_property(), false)
                        .static_resource(Layoutable::width_property(), "ThumbWidth")
                        .static_resource(Layoutable::height_property(), "ThumbHeight")
                        .static_resource(Border::corner_radius_property(), "ThumbCornerRadius")
                        .dynamic(Border::background_property(), "AccentFillColorDisabledBrush")
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Top)
                        .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right)
                        .control(),
                    t.make(Border::new())
                        .name("PART_VerticalThumb")
                        .static_resource(Layoutable::width_property(), "ThumbWidth")
                        .static_resource(Layoutable::height_property(), "ThumbHeight")
                        .static_resource(Border::corner_radius_property(), "ThumbCornerRadius")
                        .dynamic(Border::background_property(), "VerticalThumbBrush")
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Top)
                        .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right)
                        .control(),
                ])
                .control(),
            t.make(RepeatButton::new())
                .name("PART_VerticalDecrementRepeatButton")
                .set(Grid::row_property(), 2)
                .static_resource(StyledElement::theme_property(), "ScrollButtonStyle")
                .set(
                    AutomationProperties::accessibility_view_property(),
                    AccessibilityView::Raw,
                )
                .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right)
                .set(InputElement::is_tab_stop_property(), false)
                .content(
                    ContentControl::content_property(),
                    t.make(Path::new())
                        .name("PART_VerticalDecrementRepeatIcon")
                        .static_resource(Path::data_property(), "GlyphGeometryEDDC")
                        .bind(
                            Shape::fill_property(),
                            path()
                                .ancestor_of::<RepeatButton>(0)
                                .prop(TemplatedControl::foreground_property())
                                .binding(),
                        )
                        .set(Shape::stretch_property(), Stretch::Uniform)
                        .static_resource(Layoutable::width_property(), "ScrollButtonFontSize"),
                )
                .control(),
        ])
        .control())
}

/// `DefaultAnnotatedScrollBarStyle`: a control theme of `AnnotatedScrollBar`.
fn default_annotated_scroll_bar_style(theme: &StyleBuilder) -> Result {
    theme.target::<AnnotatedScrollBar>();
    theme.static_resource(Layoutable::min_width_property(), "LabelsGridMinWidth")?;
    theme.set(InputElement::is_tab_stop_property(), false);
    theme.set(
        AnnotatedScrollBar::label_template_property(),
        Some(data_template_of::<AnnotatedScrollBarLabel>(
            theme.scope(),
            default_annotated_scroll_bar_style_data_template,
        )),
    );
    theme.template(default_annotated_scroll_bar_style_template);
    Ok(())
}

/// The default control theme of `AnnotatedScrollBar`.
fn annotated_scroll_bar_theme(theme: &StyleBuilder) -> Result {
    theme.target::<AnnotatedScrollBar>();
    theme.based_on("DefaultAnnotatedScrollBarStyle")?;
    Ok(())
}
