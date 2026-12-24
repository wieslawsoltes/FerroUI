//! `Controls/ScrollView.xaml`, converted from XAML by `scripts/themes/xaml_to_rust.py` (#988).
//!
//! Generated: change the document or the converter and run the converter again
//! (docs/xaml-themes.md, section 10). The header of the document:
//!
//! Ported from microsoft-ui-xaml (https://github.com/microsoft/microsoft-ui-xaml),
//! commit 7e4b0c2096be402f51cc8f7d203ebf67cff183d0:
//!   controls/dev/ScrollView/ScrollView.xaml (DefaultScrollViewStyle; its resources are
//!   Resources/ScrollView_themeresources.xaml)
//! Copyright (c) Microsoft Corporation. Licensed under the MIT License (see NOTICE.md of the crate).
//!
//! Translation notes (docs/porting/winui-theme.md, section 4; docs/porting/winui-controls.md,
//! section 10.12):
//! - The parts are WinUI's: PART_Root, PART_ScrollPresenter (FerroUI's ScrollPresenter, which
//!   hosts a scroll viewer without bars), PART_HorizontalScrollBar, PART_VerticalScrollBar and
//!   PART_ScrollBarsSeparator. The view drives each bar through a scroll controller, which sets its
//!   range, value and viewport, as WinUI's ScrollBarController does.
//! - The Grid around each bar binds IsVisible to ComputedHorizontalScrollBarVisibility and
//!   ComputedVerticalScrollBarVisibility (a bool here, WinUI's Visibility); its Padding,
//!   ScrollViewScrollBarsMargin, is the margin of the bar.
//! - PART_Root is a Border with the border and the corner radius of the view, which clips the
//!   content to its rounded corners (ContentClipped, the default state of ContentClippingStates).
//! - ScrollingIndicatorStates (the IndicatorMode of the bars) and the delays of
//!   ScrollBarsSeparatorStates are left out: the bars of FerroUI show their collapsed indicator and
//!   expand under the pointer, as in the scroll viewer of this theme; the separator keeps its
//!   opacity 0 (its brush is transparent in every variant) and shows only when both bars do.
//! - UseSystemFocusVisuals is left out (the focus visual of the view is the theme's).

#![allow(unused_imports, clippy::all)]

use crate::rust_theme::prelude::*;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::input::InputElement;
use ferroui_base::layout::Layoutable;
use ferroui_base::layout::Orientation;
use ferroui_base::media::Brush;
use ferroui_base::Visual;
use ferroui_controls::primitives::ScrollBar;
use ferroui_controls::primitives::ScrollPresenter;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::Border;
use ferroui_controls::ColumnDefinitions;
use ferroui_controls::Control;
use ferroui_controls::Decorator;
use ferroui_controls::Grid;
use ferroui_controls::RowDefinitions;
use ferroui_controls::ScrollView;
use ferroui_controls::ScrollingChainMode;
use ferroui_controls::ScrollingContentOrientation;
use ferroui_controls::ScrollingInputKinds;
use ferroui_controls::ScrollingRailMode;
use ferroui_controls::ScrollingScrollMode;
use ferroui_controls::ScrollingZoomMode;
use ferroui_markup_xaml::rust_theme::type_key;

/// Adds the resources of the document to `resources`.
pub(crate) fn merge(resources: &Resources) -> Result {
    resources.control_theme("DefaultScrollViewStyle", default_scroll_view_style);
    resources.control_theme(type_key::<ScrollView>(), scroll_view_theme);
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

/// The template of `ScrollView` of `default_scroll_view_style`.
fn default_scroll_view_style_template(t: &Template<ScrollView>) -> Result<Ref<Control>> {
    Ok(t.make(Border::new())
        .name("PART_Root")?
        .template_bind(
            Border::border_brush_property(),
            TemplatedControl::border_brush_property(),
        )
        .template_bind(
            Border::border_thickness_property(),
            TemplatedControl::border_thickness_property(),
        )
        .template_bind(
            Border::corner_radius_property(),
            TemplatedControl::corner_radius_property(),
        )
        .set(Visual::clip_to_bounds_property(), true)
        .child(
            Decorator::child_property(),
            t.make(Grid::new())
                .with(|e| {
                    e.set_column_definitions(literal(ColumnDefinitions::parse("*,Auto"))?);
                    Ok(())
                })?
                .with(|e| {
                    e.set_row_definitions(literal(RowDefinitions::parse("*,Auto"))?);
                    Ok(())
                })?
                .children([
                    t.make(ScrollPresenter::new())
                        .name("PART_ScrollPresenter")?
                        .set(Grid::column_span_property(), 2)
                        .set(Grid::row_span_property(), 2)
                        .template_bind(
                            ScrollPresenter::background_property(),
                            TemplatedControl::background_property(),
                        )
                        .template_bind(ScrollPresenter::content_property(), ScrollView::content_property())
                        .template_bind(Layoutable::margin_property(), TemplatedControl::padding_property())
                        .template_bind(
                            ScrollPresenter::content_orientation_property(),
                            ScrollView::content_orientation_property(),
                        )
                        .template_bind(
                            ScrollPresenter::horizontal_scroll_chain_mode_property(),
                            ScrollView::horizontal_scroll_chain_mode_property(),
                        )
                        .template_bind(
                            ScrollPresenter::horizontal_scroll_mode_property(),
                            ScrollView::horizontal_scroll_mode_property(),
                        )
                        .template_bind(
                            ScrollPresenter::horizontal_scroll_rail_mode_property(),
                            ScrollView::horizontal_scroll_rail_mode_property(),
                        )
                        .template_bind(
                            ScrollPresenter::vertical_scroll_chain_mode_property(),
                            ScrollView::vertical_scroll_chain_mode_property(),
                        )
                        .template_bind(
                            ScrollPresenter::vertical_scroll_mode_property(),
                            ScrollView::vertical_scroll_mode_property(),
                        )
                        .template_bind(
                            ScrollPresenter::vertical_scroll_rail_mode_property(),
                            ScrollView::vertical_scroll_rail_mode_property(),
                        )
                        .template_bind(
                            ScrollPresenter::zoom_chain_mode_property(),
                            ScrollView::zoom_chain_mode_property(),
                        )
                        .template_bind(ScrollPresenter::zoom_mode_property(), ScrollView::zoom_mode_property())
                        .template_bind(
                            ScrollPresenter::ignored_input_kinds_property(),
                            ScrollView::ignored_input_kinds_property(),
                        )
                        .template_bind(
                            ScrollPresenter::min_zoom_factor_property(),
                            ScrollView::min_zoom_factor_property(),
                        )
                        .template_bind(
                            ScrollPresenter::max_zoom_factor_property(),
                            ScrollView::max_zoom_factor_property(),
                        )
                        .template_bind(
                            ScrollPresenter::horizontal_anchor_ratio_property(),
                            ScrollView::horizontal_anchor_ratio_property(),
                        )
                        .template_bind(
                            ScrollPresenter::vertical_anchor_ratio_property(),
                            ScrollView::vertical_anchor_ratio_property(),
                        )
                        .control(),
                    t.make(Grid::new())
                        .set(Grid::row_property(), 1)
                        .template_bind(
                            Visual::is_visible_property(),
                            ScrollView::computed_horizontal_scroll_bar_visibility_property(),
                        )
                        .children([t
                            .make(ScrollBar::new())
                            .name("PART_HorizontalScrollBar")?
                            .dynamic(Layoutable::margin_property(), "ScrollViewScrollBarsMargin")
                            .set(ScrollBar::orientation_property(), Orientation::Horizontal)
                            .control()])
                        .control(),
                    t.make(Grid::new())
                        .set(Grid::column_property(), 1)
                        .template_bind(
                            Visual::is_visible_property(),
                            ScrollView::computed_vertical_scroll_bar_visibility_property(),
                        )
                        .children([t
                            .make(ScrollBar::new())
                            .name("PART_VerticalScrollBar")?
                            .dynamic(Layoutable::margin_property(), "ScrollViewScrollBarsMargin")
                            .set(ScrollBar::orientation_property(), Orientation::Vertical)
                            .control()])
                        .control(),
                    t.make(Border::new())
                        .name("PART_ScrollBarsSeparator")?
                        .set(Grid::row_property(), 1)
                        .set(Grid::column_property(), 1)
                        .set(Visual::opacity_property(), 0.0)
                        .dynamic(Border::background_property(), "ScrollViewScrollBarsSeparatorBackground")
                        .control(),
                ]),
        )
        .control())
}

/// `DefaultScrollViewStyle`: a control theme of `ScrollView`.
fn default_scroll_view_style(theme: &StyleBuilder) -> Result {
    theme.target::<ScrollView>();
    theme.set(
        TemplatedControl::background_property(),
        Some(literal(Brush::parse("Transparent"))?),
    );
    theme.set(InputElement::is_tab_stop_property(), false);
    theme.set(
        ScrollView::content_orientation_property(),
        ScrollingContentOrientation::Vertical,
    );
    theme.set(
        ScrollView::horizontal_scroll_chain_mode_property(),
        ScrollingChainMode::Auto,
    );
    theme.set(ScrollView::horizontal_scroll_mode_property(), ScrollingScrollMode::Auto);
    theme.set(
        ScrollView::horizontal_scroll_rail_mode_property(),
        ScrollingRailMode::Enabled,
    );
    theme.set(
        ScrollView::vertical_scroll_chain_mode_property(),
        ScrollingChainMode::Auto,
    );
    theme.set(ScrollView::vertical_scroll_mode_property(), ScrollingScrollMode::Auto);
    theme.set(
        ScrollView::vertical_scroll_rail_mode_property(),
        ScrollingRailMode::Enabled,
    );
    theme.set(ScrollView::zoom_chain_mode_property(), ScrollingChainMode::Auto);
    theme.set(ScrollView::zoom_mode_property(), ScrollingZoomMode::Disabled);
    theme.set(ScrollView::ignored_input_kinds_property(), ScrollingInputKinds::NONE);
    theme.set(ScrollView::min_zoom_factor_property(), 0.1);
    theme.set(ScrollView::max_zoom_factor_property(), 10.0);
    theme.set(ScrollView::horizontal_anchor_ratio_property(), 0.0);
    theme.set(ScrollView::vertical_anchor_ratio_property(), 0.0);
    theme.dynamic(TemplatedControl::corner_radius_property(), "ControlCornerRadius");
    theme.template(default_scroll_view_style_template);
    Ok(())
}

/// The default control theme of `ScrollView`.
fn scroll_view_theme(theme: &StyleBuilder) -> Result {
    theme.target::<ScrollView>();
    theme.based_on("DefaultScrollViewStyle")?;
    Ok(())
}
