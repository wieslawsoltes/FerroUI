//! `Controls/RefreshVisualizer.xaml`, converted from XAML by `scripts/themes/xaml_to_rust.py` (#988).
//!
//! Generated: change the document or the converter and run the converter again
//! (docs/xaml-themes.md, section 10). The header of the document:
//!
//! Ported from microsoft-ui-xaml (https://github.com/microsoft/microsoft-ui-xaml),
//! commit 7e4b0c2096be402f51cc8f7d203ebf67cff183d0:
//!   controls/dev/PullToRefresh/RefreshVisualizer/RefreshVisualizer.xaml (the implicit style; the
//!   resources of controls/dev/PullToRefresh/RefreshVisualizer/RefreshVisualizer_themeresources.xaml
//!   are Resources/RefreshVisualizer_themeresources.xaml)
//!   controls/dev/PullToRefresh/RefreshVisualizer/RefreshVisualizer.cpp (the default content)
//! Copyright (c) Microsoft Corporation. Licensed under the MIT License (see NOTICE.md of the crate).
//!
//! Translation notes (docs/porting/winui-theme.md, section 4):
//! - Root is PART_Root, the grid into which FerroUI's RefreshVisualizer puts its content, as
//!   WinUI's.
//! - The default content: WinUI's control creates a SymbolIcon of Symbol.Refresh (the glyph E72C
//!   of the symbol font at the 20 px of a SymbolIcon) of 30 x 30 when it has no content. FerroUI's
//!   control creates none; the theme sets it, as the Fluent theme does: a Grid of 30 x 30 with a
//!   Path of GlyphGeometryE72C, 16 px wide, filled with the foreground of the visualizer (which a
//!   SymbolIcon inherits).
//! - The FerroUI contract: the visualizer is not hit-testable (IsHitTestVisible="False"), as in the
//!   Fluent theme, so that it does not take the input of the content it lies over.
//! - Not in WinUI (#1843): on Android and iOS the content is the indicator of the platform
//!   (docs/porting/native-os-integration.md, "Pull to refresh").

#![allow(unused_imports, clippy::all)]

use crate::rust_theme::prelude::*;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::input::InputElement;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::layout::Layoutable;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::transformation::TransformOperations;
use ferroui_base::media::BoxShadows;
use ferroui_base::media::Geometry;
use ferroui_base::media::PenLineCap;
use ferroui_base::media::Stretch;
use ferroui_base::CornerRadius;
use ferroui_base::Visual;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::shapes::Path;
use ferroui_controls::shapes::Shape;
use ferroui_controls::Border;
use ferroui_controls::ContentControl;
use ferroui_controls::Control;
use ferroui_controls::Decorator;
use ferroui_controls::Grid;
use ferroui_controls::Panel;
use ferroui_controls::RefreshVisualizer;
use ferroui_markup_xaml::rust_theme::on_platform;
use ferroui_markup_xaml::rust_theme::type_key;

/// Adds the resources of the document to `resources`.
pub(crate) fn merge(resources: &Resources) -> Result {
    resources.control_theme(type_key::<RefreshVisualizer>(), refresh_visualizer_theme);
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

/// The value of `Content` of `refresh_visualizer_theme`, made for each control.
fn refresh_visualizer_theme_content_template(t: &Template<Control>) -> Result<Option<ferroui_base::BoxedValue>> {
    Ok(value(
        t.make(Panel::new())
            .set(Layoutable::width_property(), 40.0)
            .set(Layoutable::height_property(), 40.0)
            .children([
                t.make(Grid::new())
                    .set(Layoutable::width_property(), 30.0)
                    .set(Layoutable::height_property(), 30.0)
                    .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Center)
                    .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center)
                    .set(
                        Visual::is_visible_property(),
                        on_platform(true, &[("Android", false), ("iOS", false)]),
                    )
                    .children([t
                        .make(Path::new())
                        .static_resource(Path::data_property(), "GlyphGeometryE72C")
                        .bind(
                            Shape::fill_property(),
                            path()
                                .ancestor_of::<RefreshVisualizer>(0)
                                .prop(TemplatedControl::foreground_property())
                                .binding(),
                        )
                        .set(Shape::stretch_property(), Stretch::Uniform)
                        .set(Layoutable::width_property(), 16.0)
                        .set(Layoutable::height_property(), 16.0)
                        .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Center)
                        .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center)
                        .control()])
                    .control(),
                t.make(Border::new())
                    .set(Layoutable::width_property(), 40.0)
                    .set(Layoutable::height_property(), 40.0)
                    .set(Border::corner_radius_property(), CornerRadius::uniform(20.0))
                    .dynamic(Border::background_property(), "SolidBackgroundFillColorTertiaryBrush")
                    .set(
                        Border::box_shadow_property(),
                        literal(BoxShadows::parse("0 1 3 0 #4D000000"))?,
                    )
                    .set(Visual::is_visible_property(), on_platform(false, &[("Android", true)]))
                    .child(
                        Decorator::child_property(),
                        t.make(Path::new())
                            .set(Layoutable::width_property(), 20.0)
                            .set(Layoutable::height_property(), 20.0)
                            .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Center)
                            .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center)
                            .set(
                                Path::data_property(),
                                Some(literal(Geometry::parse("M 10,1 A 9,9 0 1 1 1,10"))?),
                            )
                            .dynamic(Shape::stroke_property(), "AccentFillColorDefaultBrush")
                            .set(Shape::stroke_thickness_property(), 2.5)
                            .set(Shape::stroke_line_cap_property(), PenLineCap::Round),
                    )
                    .control(),
                t.make(Panel::new())
                    .set(Layoutable::width_property(), 28.0)
                    .set(Layoutable::height_property(), 28.0)
                    .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Center)
                    .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center)
                    .set(Visual::is_visible_property(), on_platform(false, &[("iOS", true)]))
                    .children([
                        t.make(Path::new())
                            .set(Layoutable::width_property(), 28.0)
                            .set(Layoutable::height_property(), 28.0)
                            .set(
                                Path::data_property(),
                                Some(literal(Geometry::parse("M 14,3 L 14,8.5"))?),
                            )
                            .dynamic(Shape::stroke_property(), "TextFillColorSecondaryBrush")
                            .set(Shape::stroke_thickness_property(), 2.5)
                            .set(Shape::stroke_line_cap_property(), PenLineCap::Round)
                            .set(Visual::opacity_property(), 1.0)
                            .set(
                                Visual::render_transform_property(),
                                Some(literal(TransformOperations::parse("rotate(0deg)"))?),
                            )
                            .control(),
                        t.make(Path::new())
                            .set(Layoutable::width_property(), 28.0)
                            .set(Layoutable::height_property(), 28.0)
                            .set(
                                Path::data_property(),
                                Some(literal(Geometry::parse("M 14,3 L 14,8.5"))?),
                            )
                            .dynamic(Shape::stroke_property(), "TextFillColorSecondaryBrush")
                            .set(Shape::stroke_thickness_property(), 2.5)
                            .set(Shape::stroke_line_cap_property(), PenLineCap::Round)
                            .set(Visual::opacity_property(), 0.875)
                            .set(
                                Visual::render_transform_property(),
                                Some(literal(TransformOperations::parse("rotate(45deg)"))?),
                            )
                            .control(),
                        t.make(Path::new())
                            .set(Layoutable::width_property(), 28.0)
                            .set(Layoutable::height_property(), 28.0)
                            .set(
                                Path::data_property(),
                                Some(literal(Geometry::parse("M 14,3 L 14,8.5"))?),
                            )
                            .dynamic(Shape::stroke_property(), "TextFillColorSecondaryBrush")
                            .set(Shape::stroke_thickness_property(), 2.5)
                            .set(Shape::stroke_line_cap_property(), PenLineCap::Round)
                            .set(Visual::opacity_property(), 0.75)
                            .set(
                                Visual::render_transform_property(),
                                Some(literal(TransformOperations::parse("rotate(90deg)"))?),
                            )
                            .control(),
                        t.make(Path::new())
                            .set(Layoutable::width_property(), 28.0)
                            .set(Layoutable::height_property(), 28.0)
                            .set(
                                Path::data_property(),
                                Some(literal(Geometry::parse("M 14,3 L 14,8.5"))?),
                            )
                            .dynamic(Shape::stroke_property(), "TextFillColorSecondaryBrush")
                            .set(Shape::stroke_thickness_property(), 2.5)
                            .set(Shape::stroke_line_cap_property(), PenLineCap::Round)
                            .set(Visual::opacity_property(), 0.625)
                            .set(
                                Visual::render_transform_property(),
                                Some(literal(TransformOperations::parse("rotate(135deg)"))?),
                            )
                            .control(),
                        t.make(Path::new())
                            .set(Layoutable::width_property(), 28.0)
                            .set(Layoutable::height_property(), 28.0)
                            .set(
                                Path::data_property(),
                                Some(literal(Geometry::parse("M 14,3 L 14,8.5"))?),
                            )
                            .dynamic(Shape::stroke_property(), "TextFillColorSecondaryBrush")
                            .set(Shape::stroke_thickness_property(), 2.5)
                            .set(Shape::stroke_line_cap_property(), PenLineCap::Round)
                            .set(Visual::opacity_property(), 0.5)
                            .set(
                                Visual::render_transform_property(),
                                Some(literal(TransformOperations::parse("rotate(180deg)"))?),
                            )
                            .control(),
                        t.make(Path::new())
                            .set(Layoutable::width_property(), 28.0)
                            .set(Layoutable::height_property(), 28.0)
                            .set(
                                Path::data_property(),
                                Some(literal(Geometry::parse("M 14,3 L 14,8.5"))?),
                            )
                            .dynamic(Shape::stroke_property(), "TextFillColorSecondaryBrush")
                            .set(Shape::stroke_thickness_property(), 2.5)
                            .set(Shape::stroke_line_cap_property(), PenLineCap::Round)
                            .set(Visual::opacity_property(), 0.375)
                            .set(
                                Visual::render_transform_property(),
                                Some(literal(TransformOperations::parse("rotate(225deg)"))?),
                            )
                            .control(),
                        t.make(Path::new())
                            .set(Layoutable::width_property(), 28.0)
                            .set(Layoutable::height_property(), 28.0)
                            .set(
                                Path::data_property(),
                                Some(literal(Geometry::parse("M 14,3 L 14,8.5"))?),
                            )
                            .dynamic(Shape::stroke_property(), "TextFillColorSecondaryBrush")
                            .set(Shape::stroke_thickness_property(), 2.5)
                            .set(Shape::stroke_line_cap_property(), PenLineCap::Round)
                            .set(Visual::opacity_property(), 0.25)
                            .set(
                                Visual::render_transform_property(),
                                Some(literal(TransformOperations::parse("rotate(270deg)"))?),
                            )
                            .control(),
                        t.make(Path::new())
                            .set(Layoutable::width_property(), 28.0)
                            .set(Layoutable::height_property(), 28.0)
                            .set(
                                Path::data_property(),
                                Some(literal(Geometry::parse("M 14,3 L 14,8.5"))?),
                            )
                            .dynamic(Shape::stroke_property(), "TextFillColorSecondaryBrush")
                            .set(Shape::stroke_thickness_property(), 2.5)
                            .set(Shape::stroke_line_cap_property(), PenLineCap::Round)
                            .set(Visual::opacity_property(), 0.125)
                            .set(
                                Visual::render_transform_property(),
                                Some(literal(TransformOperations::parse("rotate(315deg)"))?),
                            )
                            .control(),
                    ])
                    .control(),
            ])
            .end(),
    ))
}

/// The template of `RefreshVisualizer` of `refresh_visualizer_theme`.
fn refresh_visualizer_theme_template(t: &Template<RefreshVisualizer>) -> Result<Ref<Control>> {
    Ok(t.make(Grid::new())
        .name("PART_Root")
        .set(Layoutable::min_height_property(), 80.0)
        .template_bind(Panel::background_property(), TemplatedControl::background_property())
        .control())
}

/// The default control theme of `RefreshVisualizer`.
fn refresh_visualizer_theme(theme: &StyleBuilder) -> Result {
    theme.target::<RefreshVisualizer>();
    theme.dynamics(&[
        (
            TemplatedControl::background_property().property(),
            "RefreshVisualizerBackground",
        ),
        (
            TemplatedControl::foreground_property().property(),
            "RefreshVisualizerForeground",
        ),
    ]);
    theme.set(InputElement::is_tab_stop_property(), false);
    theme.set(InputElement::is_hit_test_visible_property(), false);
    theme.set(Layoutable::height_property(), 100.0);
    // #1843: the indicator of the platform, chosen with OnPlatform (drawn as paths, on the GPU).
    // The visualizer turns and fades this content with the pull and spins it while refreshing.
    // - Windows, macOS, Linux and the browser: the refresh glyph of WinUI, the SymbolIcon of
    //   Symbol.Refresh of 30 x 30 the control of WinUI creates.
    // - Android: the circular indicator of SwipeRefreshLayout, an arc of three quarters of a turn
    //   on a raised disc of 40 dp.
    // - iOS: the spinner of UIRefreshControl, eight spokes whose opacity falls around the circle.
    theme.set_template(
        ContentControl::content_property(),
        refresh_visualizer_theme_content_template,
    );
    theme.template(refresh_visualizer_theme_template);
    Ok(())
}
