//! `Controls/ContentDialog.xaml`, converted from XAML by `scripts/themes/xaml_to_rust.py` (#988).
//!
//! Generated: change the document or the converter and run the converter again
//! (docs/xaml-themes.md, section 10). The header of the document:
//!
//! Ported from microsoft-ui-xaml (https://github.com/microsoft/microsoft-ui-xaml),
//! commit 7e4b0c2096be402f51cc8f7d203ebf67cff183d0:
//!   controls/dev/CommonStyles/ContentDialog_themeresources.xaml (DefaultContentDialogStyle and the
//!   implicit style of ContentDialog; its resources are Resources/ContentDialog_themeresources.xaml)
//! Copyright (c) Microsoft Corporation. Licensed under the MIT License (see NOTICE.md of the crate).
//!
//! Translation notes (docs/porting/winui-theme.md, section 4):
//! - The visual states are pseudo-classes the control sets: :showing, :full-size, the
//!   ButtonsVisibilityStates and the DefaultButtonStates.
//! - The transitions of DialogShowingStates are played by the control on BackgroundElement.
//! - Grids with a padding or a border are Borders. CommandSpace's five columns are a UniformGrid of
//!   the visible buttons; a single button takes the second of two columns, as in the source.
//! - The button style properties and DialogBorderStates have no counterpart.

#![allow(unused_imports, clippy::all)]

use crate::rust_theme::prelude::*;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::input::InputElement;
use ferroui_base::input::KeyboardNavigation;
use ferroui_base::input::KeyboardNavigationMode;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::layout::Layoutable;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::BackgroundSizing;
use ferroui_base::media::FontWeight;
use ferroui_base::media::TextWrapping;
use ferroui_base::RelativePoint;
use ferroui_base::StyledElement;
use ferroui_base::Visual;
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::primitives::UniformGrid;
use ferroui_controls::shapes::Rectangle;
use ferroui_controls::shapes::Shape;
use ferroui_controls::Border;
use ferroui_controls::Button;
use ferroui_controls::ContentControl;
use ferroui_controls::ContentDialog;
use ferroui_controls::Control;
use ferroui_controls::Decorator;
use ferroui_controls::Grid;
use ferroui_controls::RowDefinitions;
use ferroui_controls::ScrollViewer;
use ferroui_markup_xaml::rust_theme::class;
use ferroui_markup_xaml::rust_theme::named;
use ferroui_markup_xaml::rust_theme::type_key;

/// Adds the resources of the document to `resources`.
pub(crate) fn merge(resources: &Resources) -> Result {
    resources.control_theme("DefaultContentDialogStyle", default_content_dialog_style);
    resources.control_theme(type_key::<ContentDialog>(), content_dialog_theme);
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

/// The template of `ContentDialog` of `default_content_dialog_style`.
fn default_content_dialog_style_template(t: &Template<ContentDialog>) -> Result<Ref<Control>> {
    Ok(t.make(Grid::new())
        .name("LayoutRoot")?
        .set(Visual::is_visible_property(), false)
        .children([
            t.make(Rectangle::new())
                .name("SmokeLayerBackground")?
                .dynamic(Shape::fill_property(), "ContentDialogSmokeFill")
                .control(),
            t.make(Border::new())
                .name("BackgroundElement")?
                .template_bind(Border::background_property(), TemplatedControl::background_property())
                .template_bind(
                    Border::border_thickness_property(),
                    TemplatedControl::border_thickness_property(),
                )
                .template_bind(
                    Border::border_brush_property(),
                    TemplatedControl::border_brush_property(),
                )
                .set(Border::background_sizing_property(), BackgroundSizing::InnerBorderEdge)
                .template_bind(
                    Border::corner_radius_property(),
                    TemplatedControl::corner_radius_property(),
                )
                .set(Visual::clip_to_bounds_property(), true)
                .dynamic(Layoutable::min_width_property(), "ContentDialogMinWidth")
                .dynamic(Layoutable::max_width_property(), "ContentDialogMaxWidth")
                .dynamic(Layoutable::min_height_property(), "ContentDialogMinHeight")
                .dynamic(Layoutable::max_height_property(), "ContentDialogMaxHeight")
                .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Center)
                .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Center)
                .set(
                    Visual::render_transform_origin_property(),
                    literal(RelativePoint::parse("50%,50%"))?,
                )
                .set(
                    KeyboardNavigation::tab_navigation_property(),
                    KeyboardNavigationMode::Cycle,
                )
                .child(
                    Decorator::child_property(),
                    t.make(Grid::new())
                        .name("DialogSpace")?
                        .with(|e| {
                            e.set_row_definitions(literal(RowDefinitions::parse("*,Auto"))?);
                            Ok(())
                        })?
                        .children([
                            t.make(ScrollViewer::new())
                                .name("ContentScrollViewer")?
                                .set(
                                    ScrollViewer::horizontal_scroll_bar_visibility_property(),
                                    ScrollBarVisibility::Disabled,
                                )
                                .set(
                                    ScrollViewer::vertical_scroll_bar_visibility_property(),
                                    ScrollBarVisibility::Disabled,
                                )
                                .set(InputElement::is_tab_stop_property(), false)
                                .content(
                                    ContentControl::content_property(),
                                    t.make(Border::new())
                                        .dynamic(Border::background_property(), "ContentDialogTopOverlay")
                                        .dynamic(Decorator::padding_property(), "ContentDialogPadding")
                                        .dynamic(Border::border_thickness_property(), "ContentDialogSeparatorThickness")
                                        .dynamic(Border::border_brush_property(), "ContentDialogSeparatorBorderBrush")
                                        .child(
                                            Decorator::child_property(),
                                            t.make(Grid::new())
                                                .with(|e| {
                                                    e.set_row_definitions(literal(RowDefinitions::parse("Auto,*"))?);
                                                    Ok(())
                                                })?
                                                .children([
                                                    t.make(ContentPresenter::new())
                                                        .name("Title")?
                                                        .dynamic(
                                                            Layoutable::margin_property(),
                                                            "ContentDialogTitleMargin",
                                                        )
                                                        .template_bind(
                                                            ContentPresenter::content_property(),
                                                            ContentDialog::title_property(),
                                                        )
                                                        .template_bind(
                                                            ContentPresenter::content_template_property(),
                                                            ContentDialog::title_template_property(),
                                                        )
                                                        .set(ContentPresenter::font_size_property(), 20.0)
                                                        .dynamic(
                                                            ContentPresenter::font_family_property(),
                                                            "ContentControlThemeFontFamily",
                                                        )
                                                        .set(
                                                            ContentPresenter::font_weight_property(),
                                                            FontWeight::SemiBold,
                                                        )
                                                        .template_bind(
                                                            ContentPresenter::foreground_property(),
                                                            TemplatedControl::foreground_property(),
                                                        )
                                                        .set(
                                                            ContentPresenter::text_wrapping_property(),
                                                            TextWrapping::Wrap,
                                                        )
                                                        .set(ContentPresenter::max_lines_property(), 2)
                                                        .control(),
                                                    t.make(ContentPresenter::new())
                                                        .name("Content")?
                                                        .set(Grid::row_property(), 1)
                                                        .template_bind(
                                                            ContentPresenter::content_property(),
                                                            ContentControl::content_property(),
                                                        )
                                                        .template_bind(
                                                            ContentPresenter::content_template_property(),
                                                            ContentControl::content_template_property(),
                                                        )
                                                        .dynamic(
                                                            ContentPresenter::font_size_property(),
                                                            "ControlContentThemeFontSize",
                                                        )
                                                        .dynamic(
                                                            ContentPresenter::font_family_property(),
                                                            "ContentControlThemeFontFamily",
                                                        )
                                                        .template_bind(
                                                            ContentPresenter::foreground_property(),
                                                            TemplatedControl::foreground_property(),
                                                        )
                                                        .set(
                                                            ContentPresenter::text_wrapping_property(),
                                                            TextWrapping::Wrap,
                                                        )
                                                        .control(),
                                                ]),
                                        ),
                                )?
                                .control(),
                            t.make(Border::new())
                                .name("CommandSpace")?
                                .set(Grid::row_property(), 1)
                                .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                                .dynamic(Decorator::padding_property(), "ContentDialogPadding")
                                .template_bind(Border::background_property(), TemplatedControl::background_property())
                                .child(
                                    Decorator::child_property(),
                                    t.make(UniformGrid::new())
                                        .name("CommandGrid")?
                                        .set(UniformGrid::rows_property(), 1)
                                        .set(UniformGrid::columns_property(), 3)
                                        .set(UniformGrid::column_spacing_property(), 8.0)
                                        .children([
                                            t.make(Button::new())
                                                .name("PrimaryButton")?
                                                .template_bind(
                                                    ContentControl::content_property(),
                                                    ContentDialog::primary_button_text_property(),
                                                )
                                                .template_bind(
                                                    InputElement::is_enabled_property(),
                                                    ContentDialog::is_primary_button_enabled_property(),
                                                )
                                                .set(
                                                    Layoutable::horizontal_alignment_property(),
                                                    HorizontalAlignment::Stretch,
                                                )
                                                .control(),
                                            t.make(Button::new())
                                                .name("SecondaryButton")?
                                                .template_bind(
                                                    ContentControl::content_property(),
                                                    ContentDialog::secondary_button_text_property(),
                                                )
                                                .template_bind(
                                                    InputElement::is_enabled_property(),
                                                    ContentDialog::is_secondary_button_enabled_property(),
                                                )
                                                .set(
                                                    Layoutable::horizontal_alignment_property(),
                                                    HorizontalAlignment::Stretch,
                                                )
                                                .control(),
                                            t.make(Button::new())
                                                .name("CloseButton")?
                                                .template_bind(
                                                    ContentControl::content_property(),
                                                    ContentDialog::close_button_text_property(),
                                                )
                                                .set(
                                                    Layoutable::horizontal_alignment_property(),
                                                    HorizontalAlignment::Stretch,
                                                )
                                                .control(),
                                        ]),
                                )
                                .control(),
                        ]),
                )
                .control(),
        ])
        .control())
}

/// `DefaultContentDialogStyle`: a control theme of `ContentDialog`.
fn default_content_dialog_style(theme: &StyleBuilder) -> Result {
    theme.target::<ContentDialog>();
    theme.dynamic(TemplatedControl::foreground_property(), "ContentDialogForeground");
    theme.dynamic(TemplatedControl::background_property(), "ContentDialogBackground");
    theme.dynamic(
        TemplatedControl::border_thickness_property(),
        "ContentDialogBorderWidth",
    );
    theme.dynamic(TemplatedControl::border_brush_property(), "ContentDialogBorderBrush");
    theme.dynamic(TemplatedControl::corner_radius_property(), "OverlayCornerRadius");
    theme.set(InputElement::is_tab_stop_property(), false);
    theme.template(default_content_dialog_style_template);
    theme.style(
        nesting().class(":showing").template().of::<Grid>().name("LayoutRoot"),
        |style| {
            style.set(Visual::is_visible_property(), true);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":full-size")
            .template()
            .of::<Border>()
            .name("BackgroundElement"),
        |style| {
            style.set(Layoutable::vertical_alignment_property(), VerticalAlignment::Stretch);
            Ok(())
        },
    )?;
    // ButtonsVisibilityStates.
    theme.style(
        nesting()
            .class(":none-visible")
            .template()
            .of::<Border>()
            .name("CommandSpace"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":primary-visible")
            .template()
            .of::<UniformGrid>()
            .name("CommandGrid"),
        |style| {
            style.set(UniformGrid::columns_property(), 2);
            style.set(UniformGrid::first_column_property(), 1);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":secondary-visible")
            .template()
            .of::<UniformGrid>()
            .name("CommandGrid"),
        |style| {
            style.set(UniformGrid::columns_property(), 2);
            style.set(UniformGrid::first_column_property(), 1);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":close-visible")
            .template()
            .of::<UniformGrid>()
            .name("CommandGrid"),
        |style| {
            style.set(UniformGrid::columns_property(), 2);
            style.set(UniformGrid::first_column_property(), 1);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":primary-secondary-visible")
            .template()
            .of::<UniformGrid>()
            .name("CommandGrid"),
        |style| {
            style.set(UniformGrid::columns_property(), 2);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":primary-close-visible")
            .template()
            .of::<UniformGrid>()
            .name("CommandGrid"),
        |style| {
            style.set(UniformGrid::columns_property(), 2);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":secondary-close-visible")
            .template()
            .of::<UniformGrid>()
            .name("CommandGrid"),
        |style| {
            style.set(UniformGrid::columns_property(), 2);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":secondary-visible")
            .template()
            .of::<Button>()
            .name("PrimaryButton"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":close-visible")
            .template()
            .of::<Button>()
            .name("PrimaryButton"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":secondary-close-visible")
            .template()
            .of::<Button>()
            .name("PrimaryButton"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":primary-visible")
            .template()
            .of::<Button>()
            .name("SecondaryButton"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":close-visible")
            .template()
            .of::<Button>()
            .name("SecondaryButton"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":primary-close-visible")
            .template()
            .of::<Button>()
            .name("SecondaryButton"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":primary-visible")
            .template()
            .of::<Button>()
            .name("CloseButton"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":secondary-visible")
            .template()
            .of::<Button>()
            .name("CloseButton"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":primary-secondary-visible")
            .template()
            .of::<Button>()
            .name("CloseButton"),
        |style| {
            style.set(Visual::is_visible_property(), false);
            Ok(())
        },
    )?;
    // DefaultButtonStates.
    theme.style(
        nesting()
            .class(":primary-default")
            .template()
            .of::<Button>()
            .name("PrimaryButton"),
        |style| {
            style.static_resource(StyledElement::theme_property(), "AccentButtonStyle")?;
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":secondary-default")
            .template()
            .of::<Button>()
            .name("SecondaryButton"),
        |style| {
            style.static_resource(StyledElement::theme_property(), "AccentButtonStyle")?;
            Ok(())
        },
    )?;
    theme.style(
        nesting()
            .class(":close-default")
            .template()
            .of::<Button>()
            .name("CloseButton"),
        |style| {
            style.static_resource(StyledElement::theme_property(), "AccentButtonStyle")?;
            Ok(())
        },
    )?;
    Ok(())
}

/// The default control theme of `ContentDialog`.
fn content_dialog_theme(theme: &StyleBuilder) -> Result {
    theme.target::<ContentDialog>();
    theme.based_on("DefaultContentDialogStyle")?;
    Ok(())
}
